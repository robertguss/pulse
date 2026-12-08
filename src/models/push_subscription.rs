use laravel::crypt::Encrypted;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
pub struct PushSubscription {
    pub id: i64,
    pub device_label: String,
    pub endpoint: String,
    pub p256dh: String,
    #[serde(skip)]
    pub auth: Encrypted<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(PushSubscription)]
pub struct PushSubscriptionFactory;

impl PushSubscriptionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PushSubscription> {
        create!(PushSubscription {
            device_label: format!("Device {}", fake.word()),
            endpoint: format!("https://fcm.googleapis.com/fcm/send/{}", fake.uuid()),
            p256dh: "BGa4N1PI79lboMR_YrwCiCsgp35DRvedt7opHcf0yM3iOBTSoQYqQLwWxAfRKE6tsDnReWmhsImkhDF_DBdkNSU",
            auth: "EvcWjEgzr4rbvhfi3yds0A",
        })
    }
}
