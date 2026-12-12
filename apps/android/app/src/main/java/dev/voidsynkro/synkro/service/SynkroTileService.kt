package dev.voidsynkro.synkro.service

import android.content.Intent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import androidx.annotation.RequiresApi
import androidx.core.content.ContextCompat

@RequiresApi(Build.VERSION_CODES.N)
class SynkroTileService : TileService() {

    override fun onStartListening() {
        super.onStartListening()
        qsTile?.apply {
            state = Tile.STATE_ACTIVE
            label = "SYNKRO Clip"
            updateTile()
        }
    }

    override fun onClick() {
        super.onClick()
        val intent = Intent(this, SynkroForegroundService::class.java).apply {
            action = SynkroForegroundService.ACTION_SEND_CLIPBOARD
        }
        ContextCompat.startForegroundService(this, intent)
    }
}
