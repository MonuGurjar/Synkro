QT += quick qml quickcontrols2 network
CONFIG += c++17

TARGET = synkro-ui
TEMPLATE = app

SOURCES += \
    src/main.cpp \
    src/IpcClient.cpp

HEADERS += \
    src/IpcClient.h

RESOURCES += qml.qrc
