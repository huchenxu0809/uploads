use std::sync::{Arc, Mutex};

use crate::{auth::Sessions, config::Config};

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Mutex<rusqlite::Connection>>,
    pub sessions: Arc<Sessions>,
    pub cfg: Arc<Config>,
}
