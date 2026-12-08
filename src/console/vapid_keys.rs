use laravel::console::{Console, command};

use crate::agent::push::generate_vapid_keypair;

#[command("pulse:vapid-keys")]
pub async fn generate_vapid_keys(console: &mut Console) -> laravel::Result<()> {
    let (public_key, private_key) = generate_vapid_keypair().map_err(laravel::Error::from)?;

    console.line(format!("VAPID_PUBLIC_KEY={public_key}"));
    console.line(format!("VAPID_PRIVATE_KEY={private_key}"));

    Ok(())
}
