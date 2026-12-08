use laravel::broadcast::Channels;

pub fn routes(channel: &mut Channels) {
    channel.private("pulse.workspace", async || true);
}
