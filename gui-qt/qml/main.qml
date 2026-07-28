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

    // 目前畫面："download" 或 "editor"
    property string currentView: "download"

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

                Item { Layout.preferredHeight: 4 }

                // ── 畫面導覽 ──
                Repeater {
                    model: [
                        { label: "🎬 影音下載", view: "download" },
                        { label: "✂ 節點剪輯", view: "editor" }
                    ]
                    delegate: Button {
                        id: navBtn
                        Layout.fillWidth: true
                        text: modelData.label
                        contentItem: Text {
                            text: navBtn.text
                            color: root.currentView === modelData.view ? "#11111B" : cText
                            font.pixelSize: 13
                            font.bold: root.currentView === modelData.view
                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                        }
                        background: Rectangle {
                            implicitHeight: 34
                            radius: 6
                            color: root.currentView === modelData.view ? cBlue
                                 : navBtn.hovered ? cSurface0 : "#262637"
                            border.color: cSurface1
                            border.width: 1
                        }
                        onClicked: root.currentView = modelData.view
                    }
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
            visible: root.currentView === "download"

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

        // ── 節點剪輯器畫面 ────────────────────────────────────────────────
        Item {
            id: editorView
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: root.currentView === "editor"

            readonly property int nodeW: 184
            readonly property int nodeH: 118

            // 圖譜狀態（JSON → JS 陣列，隨 qproperty 變動重新解析）
            property var nodes: JSON.parse(
                appModel.nodesJson && appModel.nodesJson.length > 0 ? appModel.nodesJson : "[]")
            property var wires: JSON.parse(
                appModel.wiresJson && appModel.wiresJson.length > 0 ? appModel.wiresJson : "[]")
            property var sources: JSON.parse(
                appModel.sourcesJson && appModel.sourcesJson.length > 0 ? appModel.sourcesJson : "[]")
            property var selectedNode: (appModel.selectedNodeJson && appModel.selectedNodeJson.length > 0)
                ? JSON.parse(appModel.selectedNodeJson) : null

            // 平移 / 縮放
            property real panX: 40
            property real panY: 30
            property real zoom: 1.0

            // 拖曳中的即時位置（id → {x,y}），供導線即時重繪
            property var livePos: ({})
            // 拉線狀態
            property var wiring: ({ active: false, fromId: "", mx: 0, my: 0 })

            function activeSourcePath() {
                for (var i = 0; i < sources.length; i++)
                    if (sources[i].id === appModel.activeSourceId) return sources[i].path;
                return "";
            }
            function nodeXY(id) {
                if (livePos[id] !== undefined) return livePos[id];
                for (var i = 0; i < nodes.length; i++)
                    if (nodes[i].id === id) return { x: nodes[i].x, y: nodes[i].y };
                return { x: 0, y: 0 };
            }

            onNodesChanged: wiresCanvas.requestPaint()
            onWiresChanged: wiresCanvas.requestPaint()

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 12
                spacing: 10

                // ── 工具列 ──
                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 46
                    radius: 8
                    color: "#262637"
                    border.color: cSurface1

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 10
                        anchors.rightMargin: 10
                        spacing: 8

                        GhostButton { text: "＋ 新增節點"; enabled: !appModel.editorBusy; onClicked: appModel.addNode() }
                        GhostButton { text: "🗑 刪除選取"; enabled: !appModel.editorBusy; onClicked: appModel.deleteSelected() }
                        GhostButton { text: "↺ 重置"; enabled: !appModel.editorBusy; onClicked: appModel.resetGraph() }

                        Item { Layout.fillWidth: true }

                        Text {
                            text: appModel.editorStatus
                            color: appModel.editorStatus.indexOf("✓") === 0 ? cGreen
                                 : appModel.editorStatus.indexOf("失敗") >= 0 ? cRed
                                 : cYellow
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            Layout.maximumWidth: 360
                        }

                        Item { Layout.fillWidth: true }

                        Text { text: "匯出格式"; color: cSubtext; font.pixelSize: 11 }
                        ComboBox {
                            id: exportFormatBox
                            Layout.preferredWidth: 120
                            model: ["MP4", "MKV", "MOV", "MP3（音訊）", "WAV（音訊）", "M4A（音訊）"]
                            property var values: ["mp4", "mkv", "mov", "mp3", "wav", "m4a"]
                        }
                        AccentButton {
                            text: appModel.editorBusy ? "處理中…" : "⬇ 匯出影片"
                            accent: cGreen
                            enabled: !appModel.editorBusy
                            onClicked: appModel.exportConcat(exportFormatBox.values[exportFormatBox.currentIndex])
                        }
                    }
                }

                // ── 主體：左側面板 + 右側畫布 ──
                RowLayout {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    spacing: 10

                    // 左側面板
                    Rectangle {
                        Layout.preferredWidth: 250
                        Layout.fillHeight: true
                        radius: 8
                        color: "#262637"
                        border.color: cSurface1

                        Flickable {
                            anchors.fill: parent
                            anchors.margins: 10
                            contentHeight: sideCol.implicitHeight
                            clip: true

                            ColumnLayout {
                                id: sideCol
                                width: parent.width
                                spacing: 10

                                // 來源影片
                                Text { text: "來源影片"; color: cBlue; font.pixelSize: 13; font.bold: true }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    TextField {
                                        id: srcPathInput
                                        Layout.fillWidth: true
                                        placeholderText: "貼上路徑後按 Enter"
                                        color: cText
                                        font.pixelSize: 12
                                        onAccepted: { appModel.importFiles(text); text = ""; }
                                    }
                                    GhostButton {
                                        text: "匯入"
                                        enabled: !appModel.editorBusy
                                        onClicked: { appModel.importFiles(srcPathInput.text); srcPathInput.text = ""; }
                                    }
                                }

                                ListView {
                                    id: sourcesList
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: Math.min(120, Math.max(28, count * 26))
                                    clip: true
                                    model: editorView.sources
                                    delegate: Rectangle {
                                        required property var modelData
                                        width: sourcesList.width
                                        height: 24
                                        radius: 4
                                        color: modelData.id === appModel.activeSourceId ? cSurface0 : "transparent"
                                        RowLayout {
                                            anchors.fill: parent
                                            anchors.leftMargin: 6
                                            spacing: 6
                                            Rectangle {
                                                width: 7; height: 7; radius: 3.5
                                                color: modelData.id === appModel.activeSourceId ? cGreen : cSurface1
                                            }
                                            Text {
                                                text: modelData.name
                                                color: cText
                                                font.pixelSize: 12
                                                elide: Text.ElideMiddle
                                                Layout.fillWidth: true
                                            }
                                        }
                                        MouseArea {
                                            anchors.fill: parent
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: appModel.setActiveSource(modelData.id)
                                        }
                                    }
                                }
                                Text {
                                    text: editorView.sources.length === 0 ? "尚未匯入影片" : ""
                                    color: cSurface1
                                    font.pixelSize: 11
                                }

                                Item { Layout.preferredHeight: 4 }
                                Rectangle { Layout.fillWidth: true; height: 1; color: cSurface1 }

                                // 分割
                                Text { text: "分割（對選取的來源）"; color: cBlue; font.pixelSize: 13; font.bold: true }
                                ComboBox {
                                    id: splitMethod
                                    Layout.fillWidth: true
                                    model: ["固定時間間隔", "依章節", "場景偵測", "手動時間範圍"]
                                    property var values: ["interval", "chapters", "scenes", "ranges"]
                                }
                                // 間隔參數
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    visible: splitMethod.currentIndex === 0
                                    Text { text: "每段秒數"; color: cSubtext; font.pixelSize: 11 }
                                    TextField { id: paramInterval; Layout.fillWidth: true; text: "10"; color: cText; font.pixelSize: 12 }
                                }
                                // 場景參數
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    visible: splitMethod.currentIndex === 2
                                    Text { text: "靈敏度（0–1，越小切越多）"; color: cSubtext; font.pixelSize: 11 }
                                    TextField { id: paramThreshold; Layout.fillWidth: true; text: "0.3"; color: cText; font.pixelSize: 12 }
                                }
                                // 手動範圍參數
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    visible: splitMethod.currentIndex === 3
                                    Text { text: "時間範圍（每行一段，如 0-30）"; color: cSubtext; font.pixelSize: 11 }
                                    TextArea {
                                        id: paramRanges
                                        Layout.fillWidth: true
                                        Layout.preferredHeight: 70
                                        placeholderText: "0-30\n1:00-2:30"
                                        color: cText
                                        font.pixelSize: 12
                                        wrapMode: TextEdit.Wrap
                                        background: Rectangle { radius: 4; color: "#11111B"; border.color: cSurface1 }
                                    }
                                }
                                // 章節提示
                                Text {
                                    text: "使用影片內建章節分割（無章節則無片段）。"
                                    color: cSubtext
                                    font.pixelSize: 11
                                    wrapMode: Text.Wrap
                                    Layout.fillWidth: true
                                    visible: splitMethod.currentIndex === 1
                                }
                                AccentButton {
                                    Layout.fillWidth: true
                                    text: appModel.editorBusy ? "分割中…" : "✂ 分割成節點"
                                    accent: cYellow
                                    enabled: !appModel.editorBusy
                                    onClicked: {
                                        var p = editorView.activeSourcePath();
                                        var m = splitMethod.values[splitMethod.currentIndex];
                                        if (m === "interval") appModel.splitByInterval(p, parseFloat(paramInterval.text) || 10);
                                        else if (m === "chapters") appModel.splitByChapters(p);
                                        else if (m === "scenes") appModel.splitByScenes(p, parseFloat(paramThreshold.text) || 0.3);
                                        else if (m === "ranges") appModel.splitByRanges(p, paramRanges.text);
                                    }
                                }

                                Item { Layout.preferredHeight: 4 }
                                Rectangle { Layout.fillWidth: true; height: 1; color: cSurface1 }

                                // 所選節點（修剪）
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    visible: editorView.selectedNode !== null

                                    Text { text: "所選節點"; color: cBlue; font.pixelSize: 13; font.bold: true }
                                    Text { text: "標題"; color: cSubtext; font.pixelSize: 11 }
                                    TextField {
                                        id: propTitle
                                        Layout.fillWidth: true
                                        color: cText
                                        font.pixelSize: 12
                                        text: editorView.selectedNode ? editorView.selectedNode.title : ""
                                    }
                                    Text { text: "起點（秒）"; color: cSubtext; font.pixelSize: 11 }
                                    TextField {
                                        id: propStart
                                        Layout.fillWidth: true
                                        color: cText
                                        font.pixelSize: 12
                                        text: editorView.selectedNode ? Number(editorView.selectedNode.start).toFixed(2) : "0"
                                    }
                                    Text { text: "終點（秒）"; color: cSubtext; font.pixelSize: 11 }
                                    TextField {
                                        id: propEnd
                                        Layout.fillWidth: true
                                        color: cText
                                        font.pixelSize: 12
                                        text: editorView.selectedNode ? Number(editorView.selectedNode.end).toFixed(2) : "0"
                                    }
                                    Text {
                                        text: editorView.selectedNode && editorView.selectedNode.src.length > 0
                                              ? baseName(editorView.selectedNode.src) : "（無來源）"
                                        color: cSubtext
                                        font.pixelSize: 11
                                        elide: Text.ElideMiddle
                                        Layout.fillWidth: true
                                    }
                                    AccentButton {
                                        Layout.fillWidth: true
                                        text: "套用修剪"
                                        accent: cBlue
                                        enabled: editorView.selectedNode !== null
                                        onClicked: appModel.updateNodeTrim(
                                            editorView.selectedNode.id,
                                            propTitle.text,
                                            parseFloat(propStart.text) || 0,
                                            parseFloat(propEnd.text) || 0)
                                    }
                                    GhostButton {
                                        Layout.fillWidth: true
                                        text: "▶ 預覽（開啟資料夾）"
                                        enabled: editorView.selectedNode !== null
                                        onClicked: appModel.previewNode(editorView.selectedNode.id)
                                    }
                                }
                            }
                        }
                    }

                    // 右側畫布
                    Rectangle {
                        id: canvasViewport
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        radius: 8
                        color: cBase
                        border.color: cSurface1
                        clip: true

                        // 背景：拖曳平移 / 空白處取消選取
                        MouseArea {
                            id: bgMA
                            anchors.fill: parent
                            property real startMX: 0
                            property real startMY: 0
                            property real startPX: 0
                            property real startPY: 0
                            onPressed: (mouse) => {
                                appModel.selectNone();
                                startMX = mouse.x; startMY = mouse.y;
                                startPX = editorView.panX; startPY = editorView.panY;
                            }
                            onPositionChanged: (mouse) => {
                                if (!pressed) return;
                                editorView.panX = startPX + (mouse.x - startMX);
                                editorView.panY = startPY + (mouse.y - startMY);
                            }
                        }

                        // 縮放（滾輪，以游標為中心）
                        WheelHandler {
                            target: null
                            onWheel: (wheel) => {
                                var factor = wheel.angleDelta.y > 0 ? 1.1 : 0.9;
                                var nz = Math.min(2.5, Math.max(0.3, editorView.zoom * factor));
                                var wx = (wheel.x - editorView.panX) / editorView.zoom;
                                var wy = (wheel.y - editorView.panY) / editorView.zoom;
                                editorView.zoom = nz;
                                editorView.panX = wheel.x - wx * nz;
                                editorView.panY = wheel.y - wy * nz;
                            }
                        }

                        // 世界（平移 + 縮放）
                        Item {
                            id: world
                            x: editorView.panX
                            y: editorView.panY
                            scale: editorView.zoom
                            transformOrigin: Item.TopLeft

                            // 導線層
                            Canvas {
                                id: wiresCanvas
                                x: -5000; y: -5000
                                width: 20000; height: 20000
                                onPaint: {
                                    var ctx = getContext("2d");
                                    ctx.reset();
                                    ctx.lineWidth = 2.5;
                                    for (var i = 0; i < editorView.wires.length; i++) {
                                        var w = editorView.wires[i];
                                        var a = editorView.nodeXY(w.from);
                                        var b = editorView.nodeXY(w.to);
                                        var p1x = a.x + editorView.nodeW, p1y = a.y + editorView.nodeH / 2;
                                        var p2x = b.x, p2y = b.y + editorView.nodeH / 2;
                                        var dx = Math.max(46, Math.abs(p2x - p1x) / 2);
                                        ctx.strokeStyle = w.selected ? cRed : cBlue;
                                        ctx.beginPath();
                                        ctx.moveTo(p1x, p1y);
                                        ctx.bezierCurveTo(p1x + dx, p1y, p2x - dx, p2y, p2x, p2y);
                                        ctx.stroke();
                                    }
                                    if (editorView.wiring.active) {
                                        var s = editorView.nodeXY(editorView.wiring.fromId);
                                        var sx = s.x + editorView.nodeW, sy = s.y + editorView.nodeH / 2;
                                        var ddx = Math.max(46, Math.abs(editorView.wiring.mx - sx) / 2);
                                        ctx.strokeStyle = cGreen;
                                        ctx.beginPath();
                                        ctx.moveTo(sx, sy);
                                        ctx.bezierCurveTo(sx + ddx, sy, editorView.wiring.mx - ddx, editorView.wiring.my,
                                                          editorView.wiring.mx, editorView.wiring.my);
                                        ctx.stroke();
                                    }
                                }
                            }

                            // 節點
                            Repeater {
                                id: nodesRepeater
                                model: editorView.nodes
                                delegate: Rectangle {
                                    id: nodeBox
                                    required property var modelData
                                    width: editorView.nodeW
                                    height: editorView.nodeH
                                    x: modelData.x
                                    y: modelData.y
                                    z: modelData.selected ? 2 : 1
                                    radius: 8
                                    color: cMantle
                                    border.color: modelData.selected ? cBlue : cSurface1
                                    border.width: modelData.selected ? 2 : 1

                                    onXChanged: { editorView.livePos[modelData.id] = { x: x, y: y }; wiresCanvas.requestPaint(); }
                                    onYChanged: { editorView.livePos[modelData.id] = { x: x, y: y }; wiresCanvas.requestPaint(); }

                                    ColumnLayout {
                                        anchors.fill: parent
                                        anchors.margins: 6
                                        spacing: 3

                                        RowLayout {
                                            Layout.fillWidth: true
                                            spacing: 4
                                            Text {
                                                text: modelData.title
                                                color: cText
                                                font.pixelSize: 12
                                                font.bold: true
                                                elide: Text.ElideRight
                                                Layout.fillWidth: true
                                            }
                                            Text {
                                                text: "▶"
                                                color: cGreen
                                                font.pixelSize: 11
                                                MouseArea {
                                                    anchors.fill: parent
                                                    anchors.margins: -3
                                                    cursorShape: Qt.PointingHandCursor
                                                    onClicked: appModel.previewNode(modelData.id)
                                                }
                                            }
                                        }

                                        Rectangle {
                                            Layout.fillWidth: true
                                            Layout.preferredHeight: 52
                                            radius: 4
                                            color: "#11111B"
                                            clip: true
                                            Image {
                                                anchors.fill: parent
                                                source: modelData.thumb
                                                fillMode: Image.PreserveAspectCrop
                                                asynchronous: true
                                                visible: modelData.thumb.length > 0
                                            }
                                            Text {
                                                anchors.centerIn: parent
                                                text: "▣"
                                                color: cSurface1
                                                font.pixelSize: 20
                                                visible: modelData.thumb.length === 0
                                            }
                                        }

                                        Text {
                                            text: formatDuration(modelData.start) + "–" + formatDuration(modelData.end)
                                                  + " · " + formatDuration(modelData.duration)
                                            color: cSubtext
                                            font.pixelSize: 10
                                            elide: Text.ElideRight
                                            Layout.fillWidth: true
                                        }
                                        Text {
                                            text: modelData.src.length > 0 ? baseName(modelData.src) : "（無來源）"
                                            color: cSurface1
                                            font.pixelSize: 10
                                            elide: Text.ElideMiddle
                                            Layout.fillWidth: true
                                        }
                                    }

                                    // 輸入 port（左）
                                    Rectangle {
                                        x: -6; y: editorView.nodeH / 2 - 6
                                        width: 12; height: 12; radius: 6
                                        color: cSurface0
                                        border.color: cBlue; border.width: 1.5
                                    }
                                    // 輸出 port（右）— 從這裡拖出導線
                                    Rectangle {
                                        id: outPort
                                        x: editorView.nodeW - 6; y: editorView.nodeH / 2 - 6
                                        width: 12; height: 12; radius: 6
                                        color: cGreen
                                        border.color: cGreen; border.width: 1.5
                                        MouseArea {
                                            anchors.fill: parent
                                            anchors.margins: -4
                                            cursorShape: Qt.CrossCursor
                                            onPressed: {
                                                editorView.wiring.active = true;
                                                editorView.wiring.fromId = modelData.id;
                                            }
                                            onPositionChanged: (mouse) => {
                                                var p = mapToItem(world, mouse.x, mouse.y);
                                                editorView.wiring.mx = p.x;
                                                editorView.wiring.my = p.y;
                                                wiresCanvas.requestPaint();
                                            }
                                            onReleased: (mouse) => {
                                                var p = mapToItem(world, mouse.x, mouse.y);
                                                var target = "";
                                                for (var i = 0; i < editorView.nodes.length; i++) {
                                                    var n = editorView.nodes[i];
                                                    if (p.x >= n.x && p.x <= n.x + editorView.nodeW
                                                        && p.y >= n.y && p.y <= n.y + editorView.nodeH) {
                                                        target = n.id; break;
                                                    }
                                                }
                                                var fromId = editorView.wiring.fromId;
                                                editorView.wiring.active = false;
                                                editorView.wiring.fromId = "";
                                                wiresCanvas.requestPaint();
                                                if (target !== "" && target !== fromId)
                                                    appModel.connectNodes(fromId, target);
                                            }
                                        }
                                    }

                                    // 節點本體：選取 + 拖曳
                                    MouseArea {
                                        anchors.fill: parent
                                        drag.target: nodeBox
                                        cursorShape: Qt.SizeAllCursor
                                        onPressed: (mouse) => appModel.selectNode(
                                            modelData.id, (mouse.modifiers & Qt.ShiftModifier) !== 0)
                                        onReleased: appModel.moveNode(modelData.id, nodeBox.x, nodeBox.y)
                                        z: -1
                                    }
                                }
                            }
                        }

                        // 操作提示
                        Text {
                            anchors.right: parent.right
                            anchors.bottom: parent.bottom
                            anchors.margins: 10
                            text: "拖曳節點 · 右 port 拉線到目標節點 · 滾輪縮放 · 空白處拖曳平移"
                            color: cSurface1
                            font.pixelSize: 10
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
