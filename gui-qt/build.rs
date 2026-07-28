use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(
        QmlModule::new("VideoStudio")
            .qml_file("qml/main.qml"),
    )
    .file("src/app_model.rs")
    .build();
}
