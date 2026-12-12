use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tracing::{debug, warn};

const SSDP_MULTICAST: &str = "239.255.255.250:1900";
const WAN_IP_SERVICE: &str = "urn:schemas-upnp-org:service:WANIPConnection:1";
const WAN_PPP_SERVICE: &str = "urn:schemas-upnp-org:service:WANPPPConnection:1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpnpMappingResult {
    pub external_ip: Ipv4Addr,
    pub external_port: u16,
    pub gateway_control_url: String,
}

impl UpnpMappingResult {
    pub fn external_addr(&self) -> SocketAddr {
        SocketAddr::new(IpAddr::V4(self.external_ip), self.external_port)
    }
}

/// Attempts to discover a UPnP IGD gateway on the LAN, map `local_port` (UDP),
/// and query the external IPv4 address.
pub async fn try_map_udp_port(local_ip: Ipv4Addr, local_port: u16) -> Option<UpnpMappingResult> {
    let location = discover_igd_location().await?;
    debug!(%location, "UPnP IGD discovered");

    let desc_xml = http_get(&location).await?;
    let (service_type, control_path) = extract_wan_control_url(&desc_xml)?;
    let control_url = resolve_url(&location, &control_path)?;

    add_port_mapping(&control_url, &service_type, local_ip, local_port).await?;
    let external_ip = get_external_ip(&control_url, &service_type).await?;

    Some(UpnpMappingResult {
        external_ip,
        external_port: local_port,
        gateway_control_url: control_url,
    })
}

async fn discover_igd_location() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").await.ok()?;
    let req = format!(
        "M-SEARCH * HTTP/1.1\r\n\
         HOST: {SSDP_MULTICAST}\r\n\
         MAN: \"ssdp:discover\"\r\n\
         MX: 2\r\n\
         ST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\n\r\n"
    );
    let target: SocketAddr = SSDP_MULTICAST.parse().ok()?;
    sock.send_to(req.as_bytes(), target).await.ok()?;

    let mut buf = [0u8; 2048];
    let recv = tokio::time::timeout(Duration::from_secs(2), sock.recv_from(&mut buf)).await;
    let (len, _) = match recv {
        Ok(Ok(res)) => res,
        _ => return None,
    };
    let text = String::from_utf8_lossy(&buf[..len]);
    parse_ssdp_location(&text)
}

pub fn parse_ssdp_location(response: &str) -> Option<String> {
    for line in response.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed
            .strip_prefix("LOCATION:")
            .or_else(|| trimmed.strip_prefix("location:"))
            .or_else(|| trimmed.strip_prefix("Location:"))
        {
            let url = rest.trim();
            if url.starts_with("http://") {
                return Some(url.to_string());
            }
        }
    }
    None
}

pub fn extract_wan_control_url(xml: &str) -> Option<(String, String)> {
    for svc in [WAN_IP_SERVICE, WAN_PPP_SERVICE] {
        if let Some(idx) = xml.find(svc) {
            let tail = &xml[idx..];
            let block_end = tail.find("</service>").unwrap_or(tail.len());
            let block = &tail[..block_end];
            if let Some(url) = extract_xml_tag(block, "controlURL") {
                return Some((svc.to_string(), url));
            }
        }
    }
    None
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim().to_string())
}

fn resolve_url(base: &str, path: &str) -> Option<String> {
    if path.starts_with("http://") {
        return Some(path.to_string());
    }
    let without_scheme = base.strip_prefix("http://")?;
    let host_port = without_scheme.split('/').next()?;
    let clean_path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    Some(format!("http://{host_port}{clean_path}"))
}

fn parse_http_host_path(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("http://")?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    Some((host_port.to_string(), path.to_string()))
}

async fn http_get(url: &str) -> Option<String> {
    let (host_port, path) = parse_http_host_path(url)?;
    let mut stream = tokio::time::timeout(Duration::from_secs(2), TcpStream::connect(&host_port))
        .await
        .ok()?
        .ok()?;
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.ok()?;
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(2), stream.read_to_end(&mut raw))
        .await
        .ok()?
        .ok()?;
    let text = String::from_utf8_lossy(&raw);
    let body = text.split("\r\n\r\n").nth(1).unwrap_or(&text);
    Some(body.to_string())
}

async fn soap_call(
    control_url: &str,
    service_type: &str,
    action: &str,
    body_xml: &str,
) -> Option<String> {
    let (host_port, path) = parse_http_host_path(control_url)?;
    let envelope = format!(
        "<?xml version=\"1.0\"?>\r\n\
         <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
         s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">\
         <s:Body>{body_xml}</s:Body></s:Envelope>"
    );
    let req = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {host_port}\r\n\
         Content-Type: text/xml; charset=\"utf-8\"\r\n\
         Content-Length: {}\r\n\
         SOAPAction: \"{service_type}#{action}\"\r\n\
         Connection: close\r\n\r\n\
         {envelope}",
        envelope.len()
    );
    let mut stream = tokio::time::timeout(Duration::from_secs(2), TcpStream::connect(&host_port))
        .await
        .ok()?
        .ok()?;
    stream.write_all(req.as_bytes()).await.ok()?;
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(2), stream.read_to_end(&mut raw))
        .await
        .ok()?
        .ok()?;
    Some(String::from_utf8_lossy(&raw).into_owned())
}

async fn add_port_mapping(
    control_url: &str,
    service_type: &str,
    local_ip: Ipv4Addr,
    port: u16,
) -> Option<()> {
    let body = format!(
        "<u:AddPortMapping xmlns:u=\"{service_type}\">\
         <NewRemoteHost></NewRemoteHost>\
         <NewExternalPort>{port}</NewExternalPort>\
         <NewProtocol>UDP</NewProtocol>\
         <NewInternalPort>{port}</NewInternalPort>\
         <NewInternalClient>{local_ip}</NewInternalClient>\
         <NewEnabled>1</NewEnabled>\
         <NewPortMappingDescription>SYNKRO QUIC</NewPortMappingDescription>\
         <NewLeaseDuration>3600</NewLeaseDuration>\
         </u:AddPortMapping>"
    );
    let resp = soap_call(control_url, service_type, "AddPortMapping", &body).await?;
    if resp.contains("200 OK") {
        Some(())
    } else {
        warn!("UPnP AddPortMapping failed");
        None
    }
}

async fn get_external_ip(control_url: &str, service_type: &str) -> Option<Ipv4Addr> {
    let body = format!("<u:GetExternalIPAddress xmlns:u=\"{service_type}\"/>");
    let resp = soap_call(control_url, service_type, "GetExternalIPAddress", &body).await?;
    let ip_str = extract_xml_tag(&resp, "NewExternalIPAddress")?;
    ip_str.parse::<Ipv4Addr>().ok()
}

pub fn detect_lan_ipv4() -> Option<Ipv4Addr> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if !v4.is_loopback() => Some(v4),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ssdp_and_igd_xml() {
        let ssdp = "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nLOCATION: http://192.168.1.1:5000/rootDesc.xml\r\n\r\n";
        assert_eq!(
            parse_ssdp_location(ssdp).as_deref(),
            Some("http://192.168.1.1:5000/rootDesc.xml")
        );

        let xml = r#"
        <root><device><serviceList>
          <service>
            <serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType>
            <controlURL>/ctl/IPConn</controlURL>
          </service>
        </serviceList></device></root>
        "#;
        let (svc, path) = extract_wan_control_url(xml).unwrap();
        assert_eq!(svc, WAN_IP_SERVICE);
        assert_eq!(path, "/ctl/IPConn");
        assert_eq!(
            resolve_url("http://192.168.1.1:5000/rootDesc.xml", &path).as_deref(),
            Some("http://192.168.1.1:5000/ctl/IPConn")
        );
    }
}
