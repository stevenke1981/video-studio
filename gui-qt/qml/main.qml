import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Basic
import QtQuick.Layouts
import VideoStudio

ApplicationWindow {
    id: root
    width: 1100
    height: 700
    minimumWidth: 900
    minimumHeight: 560
    visible: true
    title: "Video Studio 全能影音下載器"
    color: "#1E1E2E"

    // ── Palette (Catppuccin Mocha, matches the other GUIs) ────────────────
    readonly property color cBase: "#1E1E2E"
    readonly property color cMantle: "#181825"
    readonly property color cSurface0: "#313244"
    readonly property color cSurface1: "#45475A"
    readonly property color cText: "#CDD6F4"
    readonly property color cSubtext: "#A6ADC8"
    readonly property color cBlue: "#89B4FA"
    readonly property color cGreen: "#A6E3A1"
    readonly property color cRed: "#F38BA8"
    readonly property color cYellow: "#F9E2AF"

    AppModel {
        id: appModel
    }

    // Parsed playlist entries (re-evaluates when the JSON property changes)
    property var entries: JSON.parse(
        appModel.playlistEntriesJson && appModel.playlistEntriesJson.length > 0
        ? appModel.playlistEntriesJson : "[]")

    // Parsed download results + ffprobe media info
    property var resultFiles: JSON.parse(
        appModel.resultFilesJson && appModel.resultFilesJson.length > 0
        ? appModel.resultFilesJson : "[]")
    property var mediaInfos: JSON.parse(
        appModel.mediaInfoJson && appModel.mediaInfoJson.length > 0
        ? appModel.mediaInfoJson : "[]")

    // ── JS helpers ────────────────────────────────────────────────────────
    function infoFor(path) {
        for (var i = 0; i < mediaInfos.length; i++) {
            if (mediaInfos[i].path === path) return mediaInfos[i];
        }
        return null;
    }
    function formatSize(bytes) {
        if (bytes === undefined || bytes === null) return "—";
        var units = ["B", "KB", "MB", "GB", "TB"];
        var v = bytes, i = 0;
        while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
        return v.toFixed(i === 0 ? 0 : 1) + " " + units[i];
    }
    function formatDuration(sec) {
        if (sec === undefined || sec === null || sec <= 0) return "—";
        var s = Math.floor(sec);
        var h = Math.floor(s / 3600);
        var m = Math.floor((s % 3600) / 60);
        var ss = s % 60;
        function pad(n) { return ("0" + n).slice(-2); }
        return h > 0 ? h + ":" + pad(m) + ":" + pad(ss) : m + ":" + pad(ss);
    }
    function formatResolution(info) {
        if (!info || info.width === null || info.width === undefined
                 || info.height === null || info.height === undefined) return "—";
        return info.width + "×" + info.height;
    }
    function baseName(path) {
        var s = String(path).replace(/\\/g, "/");
        var idx = s.lastIndexOf("/");
        return idx >= 0 ? s.substring(idx + 1) : s;
    }

    // ── Reusable button styles ────────────────────────────────────────────
    component AccentButton: Button {
        property color accent: cBlue
        contentItem: Text {
            text: parent.text
            color: "#11111B"
            font.pixelSize: 13
            font.bold: true
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle {
            implicitHeight: 34
            radius: 6
            color: parent.pressed ? Qt.darker(parent.accent, 1.2)
                 : parent.hovered ? Qt.lighter(parent.accent, 1.1)
                 : parent.accent
            opacity: parent.enabled ? 1.0 : 0.4
        }
    }

    component GhostButton: Button {
        contentItem: Text {
            text: parent.text
            color: cText
            font.pixelSize: 13
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle {
            implicitHeight: 34
            radius: 6
            color: parent.pressed ? cSurface1 : parent.hovered ? cSurface0 : "#262637"
            border.color: cSurface1
            border.width: 1
        }
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // ── Sidebar ───────────────────────────────────────────────────────
        Rectangle {
            Layout.fillHeight: true
            Layout.preferredWidth: 190
            color: cMantle

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 16
                spacing: 12

                Text {
                    text: "🎬 Video Studio"
                    color: cText
                    font.pixelSize: 17
                    font.bold: true
                }
                Text {
                    text: "全能影音下載器"
                    color: cSubtext
                    font.pixelSize: 12
                }

                Item { Layout.preferredHeight: 8 }

                Text {
                    text: "工具狀態"
                    color: cSubtext
                    font.pixelSize: 12
                    font.bold: true
                }

                Repeater {
                    model: [
                        { name: "yt-dlp", ready: appModel.ytDlpReady },
                        { name: "FFmpeg", ready: appModel.ffmpegReady },
                        { name: "Deno",   ready: appModel.denoReady }
                    ]
                    RowLayout {
                        spacing: 6
                        Rectangle {
                            width: 9; height: 9; radius: 4.5
                            color: modelData.ready ? cGreen : cRed
                        }
                        Text {
                            text: modelData.name
                            color: cText
                            font.pixelSize: 12
                        }
                    }
                }

                Item { Layout.preferredHeight: 4 }

                AccentButton {
                    Layout.fillWidth: true
                    text: appModel.toolsUpdating ? "更新中..." : "更新工具"
                    accent: cYellow
                    enabled: !appModel.toolsUpdating
                    onClicked: appModel.updateTools()
                }

                Item { Layout.fillHeight: true }

                Text {
                    text: "Qt 6.7 · CXX-Qt"
                    color: cSurface1
                    font.pixelSize: 10
                }
            }
        }

        // ── Main content ──────────────────────────────────────────────────
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 20
            spacing: 14

            // URL input
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 92
                radius: 8
                color: "#262637"
                border.color: cSurface1

                ScrollView {
                    anchors.fill: parent
                    anchors.margins: 6
                    TextArea {
                        id: urlInput
                        color: cText
                        selectionColor: cBlue
                        selectedTextColor: "#11111B"
                        font.pixelSize: 13
                        placeholderText: "貼上影片或播放清單網址（每行一個）..."
                        placeholderTextColor: cSurface1
                        background: Rectangle { color: "transparent" }
                        wrapMode: TextEdit.Wrap
                    }
                }
            }

            // Options bar
            RowLayout {
                Layout.fillWidth: true
                spacing: 10

                ColumnLayout {
                    spacing: 2
                    Text { text: "畫質"; color: cSubtext; font.pixelSize: 11 }
                    ComboBox {
                        id: qualityBox
                        Layout.preferredWidth: 110
                        model: ["自動", "4K (2160p)", "2K (1440p)", "1080p", "720p", "480p"]
                        property var values: ["auto", "2160", "1440", "1080", "720", "480"]
                    }
                }

                ColumnLayout {
                    spacing: 2
                    Text { text: "格式"; color: cSubtext; font.pixelSize: 11 }
                    ComboBox {
                        id: formatBox
                        Layout.preferredWidth: 100
                        model: ["MP4", "MP3", "WAV", "WMV", "MKV", "MOV"]
                        property var values: ["mp4", "mp3", "wav", "wmv", "mkv", "mov"]
                    }
                }

                CheckBox {
                    id: subsCheck
                    text: "字幕"
                    checked: true
                    contentItem: Text {
                        text: subsCheck.text
                        color: cText
                        font.pixelSize: 12
                        verticalAlignment: Text.AlignVCenter
                        leftPadding: 4
                    }
                }

                CheckBox {
                    id: chaptersCheck
                    text: "章節分割"
                    contentItem: Text {
                        text: chaptersCheck.text
                        color: cText
                        font.pixelSize: 12
                        verticalAlignment: Text.AlignVCenter
                        leftPadding: 4
                    }
                }

                ColumnLayout {
                    spacing: 2
                    Text { text: "起始"; color: cSubtext; font.pixelSize: 11 }
                    TextField {
                        id: clipStart
                        Layout.preferredWidth: 80
                        placeholderText: "00:00"
                        color: cText
                        font.pixelSize: 12
                    }
                }
                ColumnLayout {
                    spacing: 2
                    Text { text: "結束"; color: cSubtext; font.pixelSize: 11 }
                    TextField {
                        id: clipEnd
                        Layout.preferredWidth: 80
                        placeholderText: "--:--"
                        color: cText
                        font.pixelSize: 12
                    }
                }

                Item { Layout.fillWidth: true }

                GhostButton {
                    text: "取得資訊"
                    enabled: !appModel.isDownloading
                    onClicked: appModel.fetchInfo(urlInput.text)
                }
                AccentButton {
                    text: appModel.isDownloading ? "下載中..." : "開始下載"
                    accent: cGreen
                    enabled: !appModel.isDownloading
                    onClicked: appModel.startDownload(
                        urlInput.text,
                        qualityBox.values[qualityBox.currentIndex],
                        formatBox.values[formatBox.currentIndex],
                        subsCheck.checked,
                        chaptersCheck.checked,
                        clipStart.text,
                        clipEnd.text)
                }
                AccentButton {
                    text: "停止"
                    accent: cRed
                    enabled: appModel.isDownloading
                    onClicked: appModel.stopDownload()
                }
            }

            // Content area: progress + thumbnail
            RowLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 16

                // Progress panel
                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    radius: 8
                    color: "#262637"
                    border.color: cSurface1

                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 16
                        spacing: 10

                        Text {
                            text: appModel.videoTitle.length > 0 ? appModel.videoTitle : "（尚無影片資訊）"
                            color: cText
                            font.pixelSize: 15
                            font.bold: true
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }

                        ProgressBar {
                            Layout.fillWidth: true
                            from: 0; to: 100
                            value: appModel.progress
                            background: Rectangle {
                                implicitHeight: 10
                                radius: 5
                                color: cSurface0
                            }
                            contentItem: Item {
                                Rectangle {
                                    width: parent.width * (appModel.progress / 100)
                                    height: 10
                                    radius: 5
                                    color: cBlue
                                }
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 16
                            Text {
                                text: appModel.progress >= 0 ? appModel.progress.toFixed(1) + "%" : "處理中"
                                color: cBlue
                                font.pixelSize: 13
                                font.bold: true
                            }
                            Text {
                                text: appModel.speed.length > 0 ? "⚡ " + appModel.speed : ""
                                color: cSubtext
                                font.pixelSize: 12
                            }
                            Text {
                                text: appModel.eta.length > 0 ? "⏱ ETA " + appModel.eta : ""
                                color: cSubtext
                                font.pixelSize: 12
                            }
                            Item { Layout.fillWidth: true }
                        }

                        Text {
                            text: appModel.statusText
                            color: appModel.statusText.startsWith("✗") ? cRed
                                 : appModel.statusText.startsWith("✓") ? cGreen
                                 : cYellow
                            font.pixelSize: 12
                            Layout.fillWidth: true
                            elide: Text.ElideRight
                        }

                        // Log area
                        Rectangle {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            radius: 6
                            color: "#11111B"

                            ScrollView {
                                anchors.fill: parent
                                anchors.margins: 8
                                TextArea {
                                    text: appModel.logText
                                    color: cSubtext
                                    font.family: "Consolas"
                                    font.pixelSize: 11
                                    readOnly: true
                                    wrapMode: TextEdit.Wrap
                                    background: Rectangle { color: "transparent" }
                                    cursorPosition: length
                                }
                            }
                        }
                    }
                }

                // Thumbnail panel
                Rectangle {
                    Layout.preferredWidth: 300
                    Layout.fillHeight: true
                    radius: 8
                    color: "#262637"
                    border.color: cSurface1

                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 10

                        Text {
                            text: "預覽"
                            color: cSubtext
                            font.pixelSize: 12
                            font.bold: true
                        }

                        Rectangle {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            radius: 6
                            color: "#11111B"

                            Image {
                                anchors.fill: parent
                                anchors.margins: 6
                                source: appModel.thumbnailPath
                                fillMode: Image.PreserveAspectFit
                                asynchronous: true
                                visible: appModel.thumbnailPath.length > 0
                            }

                            Text {
                                anchors.centerIn: parent
                                text: "無縮圖"
                                color: cSurface1
                                font.pixelSize: 13
                                visible: appModel.thumbnailPath.length === 0
                            }
                        }
                    }
                }
            }
        }
    }

    // ── Playlist dialog ───────────────────────────────────────────────────
    Popup {
        id: playlistPopup
        anchors.centerIn: parent
        width: 640
        height: 520
        modal: true
        visible: appModel.playlistVisible
        onClosed: appModel.playlistCancel()

        background: Rectangle {
            radius: 10
            color: cMantle
            border.color: cSurface1
        }

        ColumnLayout {
            anchors.fill: parent
            spacing: 12

            Text {
                text: "播放清單：" + appModel.playlistTitle
                color: cText
                font.pixelSize: 15
                font.bold: true
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
            Text {
                text: entries.length + " 個項目（勾選要下載的影片）"
                color: cSubtext
                font.pixelSize: 12
            }

            ListView {
                id: playlistView
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 2
                model: entries

                delegate: Rectangle {
                    width: playlistView.width
                    height: 38
                    radius: 5
                    color: index % 2 === 0 ? "#262637" : "#20202f"

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 8
                        anchors.rightMargin: 8
                        spacing: 8

                        CheckBox {
                            checked: modelData.selected
                            onToggled: appModel.setPlaylistSelected(index, checked)
                        }
                        Text {
                            text: (index + 1) + "."
                            color: cSubtext
                            font.pixelSize: 12
                        }
                        Text {
                            text: modelData.title
                            color: cText
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                        Text {
                            text: modelData.duration > 0
                                  ? Math.floor(modelData.duration / 60) + ":"
                                    + ("0" + Math.floor(modelData.duration % 60)).slice(-2)
                                  : ""
                            color: cSubtext
                            font.pixelSize: 11
                        }
                    }
                }

                ScrollBar.vertical: ScrollBar {}
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                GhostButton {
                    text: "全選"
                    onClicked: appModel.playlistSelectAll()
                }
                Item { Layout.fillWidth: true }
                GhostButton {
                    text: "取消"
                    onClicked: appModel.playlistCancel()
                }
                AccentButton {
                    text: "下載所選"
                    accent: cGreen
                    onClicked: appModel.playlistConfirm(
                        qualityBox.values[qualityBox.currentIndex],
                        formatBox.values[formatBox.currentIndex],
                        subsCheck.checked,
                        chaptersCheck.checked)
                }
            }
        }
    }

    // ── Startup tool-install prompt ───────────────────────────────────────
    Popup {
        id: toolsPopup
        anchors.centerIn: parent
        width: 460
        modal: true
        visible: appModel.toolsPromptVisible

        background: Rectangle {
            radius: 10
            color: cMantle
            border.color: cSurface1
        }

        property int missingCount:
            (appModel.ytDlpReady ? 0 : 1)
            + (appModel.ffmpegReady ? 0 : 1)
            + (appModel.denoReady ? 0 : 1)

        ColumnLayout {
            anchors.fill: parent
            spacing: 12

            Text {
                text: "⚙ 需要安裝相依工具"
                color: cText
                font.pixelSize: 16
                font.bold: true
            }
            Text {
                text: "偵測到 " + toolsPopup.missingCount + " 個工具尚未安裝"
                color: cYellow
                font.pixelSize: 13
            }
            Text {
                text: "首次使用需下載 yt-dlp、FFmpeg、Deno 等工具，用於影片下載與處理。安裝完成後即可正常使用。"
                color: cSubtext
                font.pixelSize: 12
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }

            Repeater {
                model: [
                    { name: "yt-dlp", ready: appModel.ytDlpReady },
                    { name: "FFmpeg", ready: appModel.ffmpegReady },
                    { name: "Deno",   ready: appModel.denoReady }
                ]
                RowLayout {
                    spacing: 8
                    Rectangle {
                        width: 10; height: 10; radius: 5
                        color: modelData.ready ? cGreen : cRed
                    }
                    Text {
                        text: modelData.name
                        color: cText
                        font.pixelSize: 13
                    }
                    Text {
                        text: modelData.ready ? "已安裝" : "尚未安裝"
                        color: modelData.ready ? cGreen : cRed
                        font.pixelSize: 11
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Item { Layout.fillWidth: true }
                GhostButton {
                    text: "稍後再說"
                    onClicked: appModel.dismissToolsPrompt()
                }
                AccentButton {
                    text: "⬇ 立即安裝"
                    accent: cGreen
                    onClicked: appModel.updateTools()
                }
            }
        }
    }

    // ── Download complete / media info panel ──────────────────────────────
    Popup {
        id: resultPopup
        anchors.centerIn: parent
        width: 580
        height: 560
        modal: false
        visible: resultFiles.length > 0 && !resultHidden
        property bool resultHidden: false

        // Re-open automatically whenever a new batch of results arrives.
        Connections {
            target: appModel
            function onResultFilesJsonChanged() { resultPopup.resultHidden = false }
        }

        background: Rectangle {
            radius: 10
            color: cMantle
            border.color: cSurface1
        }

        ColumnLayout {
            anchors.fill: parent
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Text {
                    text: "下載完成 / 影片資訊"
                    color: cText
                    font.pixelSize: 15
                    font.bold: true
                }
                Item { Layout.fillWidth: true }
                GhostButton {
                    text: "關閉"
                    onClicked: resultPopup.resultHidden = true
                }
            }

            Text {
                text: resultFiles.length + " 個檔案（點選檔名可開啟所在資料夾）"
                color: cSubtext
                font.pixelSize: 12
            }

            ListView {
                id: resultView
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 8
                model: resultFiles

                delegate: Rectangle {
                    width: resultView.width
                    height: fileCol.implicitHeight + 20
                    radius: 6
                    color: "#262637"
                    border.color: cSurface1

                    property var info: infoFor(modelData)

                    ColumnLayout {
                        id: fileCol
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 6

                        // Clickable file name → open parent folder
                        Item {
                            Layout.fillWidth: true
                            height: fileNameRow.implicitHeight

                            RowLayout {
                                id: fileNameRow
                                anchors.left: parent.left
                                anchors.right: parent.right
                                spacing: 6
                                Text {
                                    text: "📄"
                                    font.pixelSize: 13
                                }
                                Text {
                                    text: (info && info.file_name) ? info.file_name : baseName(modelData)
                                    color: cBlue
                                    font.pixelSize: 13
                                    font.bold: true
                                    font.underline: fileNameArea.containsMouse
                                    elide: Text.ElideMiddle
                                    Layout.fillWidth: true
                                }
                            }

                            MouseArea {
                                id: fileNameArea
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: appModel.openFolder(modelData)
                            }
                        }

                        GridLayout {
                            columns: 2
                            columnSpacing: 16
                            rowSpacing: 3
                            Layout.fillWidth: true

                            Text { text: "檔案名稱"; color: cSubtext; font.pixelSize: 11 }
                            Text {
                                text: (info && info.file_name) ? info.file_name : baseName(modelData)
                                color: cText; font.pixelSize: 11
                                elide: Text.ElideMiddle
                                Layout.fillWidth: true
                            }

                            Text { text: "解析度"; color: cSubtext; font.pixelSize: 11 }
                            Text { text: formatResolution(info); color: cText; font.pixelSize: 11 }

                            Text { text: "時長"; color: cSubtext; font.pixelSize: 11 }
                            Text { text: info ? formatDuration(info.duration) : "—"; color: cText; font.pixelSize: 11 }

                            Text { text: "影片編碼"; color: cSubtext; font.pixelSize: 11 }
                            Text { text: (info && info.video_codec) ? info.video_codec : "—"; color: cText; font.pixelSize: 11 }

                            Text { text: "音訊編碼"; color: cSubtext; font.pixelSize: 11 }
                            Text { text: (info && info.audio_codec) ? info.audio_codec : "—"; color: cText; font.pixelSize: 11 }

                            Text { text: "FPS"; color: cSubtext; font.pixelSize: 11 }
                            Text {
                                text: (info && info.fps !== null && info.fps !== undefined)
                                      ? info.fps.toFixed(2) : "—"
                                color: cText; font.pixelSize: 11
                            }

                            Text { text: "大小"; color: cSubtext; font.pixelSize: 11 }
                            Text { text: info ? formatSize(info.size_bytes) : "—"; color: cText; font.pixelSize: 11 }

                            Text { text: "格式"; color: cSubtext; font.pixelSize: 11 }
                            Text { text: (info && info.format_name) ? info.format_name : "—"; color: cText; font.pixelSize: 11 }
                        }
                    }
                }

                ScrollBar.vertical: ScrollBar {}
            }
        }
    }
}
