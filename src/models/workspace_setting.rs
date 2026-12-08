use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct WorkspaceSetting {
    pub id: i64,
    pub hourly_spend_cap_micros: Option<i64>,
    pub daily_spend_cap_micros: Option<i64>,
    #[default]
    pub routines_paused: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
