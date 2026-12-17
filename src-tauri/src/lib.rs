pub mod error;
pub mod secrets;
pub mod library;
pub mod ssh;
pub mod store;

pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("erreur au lancement de WSShelly");
}



