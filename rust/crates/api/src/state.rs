//! AppState：注入 services::AppContext / Scheduler。
use services::{AppContext, Scheduler};
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub ctx: Arc<AppContext>,
    pub scheduler: Arc<Scheduler>,
}

impl AppState {
    pub fn new(ctx: Arc<AppContext>, scheduler: Arc<Scheduler>) -> Self {
        Self { ctx, scheduler }
    }
}
