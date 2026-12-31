//! Notices that the PulseAudio (or PipeWire) server went away during a call and paces the
//! reconnects. WebRTC never reconnects a failed context by itself.

use std::time::Duration;

use libwebrtc::peer_connection_factory::PeerConnectionFactory;
use libwebrtc::peer_connection_factory::native::PeerConnectionFactoryExt;
use tokio::time::Instant;

/// WebRTC always counts its own "default" entry. A running server has at least one sink next to
/// it, a null sink when there is no hardware, so "default" alone means nobody answered.
const OUTPUTS_WITHOUT_SERVER: usize = 1;

const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerState {
    Present,
    /// Lost, and the next reconnect is not due yet.
    Waiting,
    Reconnect,
}

#[derive(Debug, Default)]
pub struct ServerWatch {
    /// Set while the server is lost.
    retry_at: Option<Instant>,
    retry_after: Duration,
}

impl ServerWatch {
    pub fn is_lost(&self) -> bool {
        self.retry_at.is_some()
    }

    /// Listing the devices can reconnect by itself, but starts no stream. So a lost server stays
    /// lost until `recovered`, whatever the count says.
    pub fn observe(&mut self, outputs: usize, now: Instant) -> ServerState {
        if self.retry_at.is_none() && outputs > OUTPUTS_WITHOUT_SERVER {
            return ServerState::Present;
        }
        if now < *self.retry_at.get_or_insert(now) {
            return ServerState::Waiting;
        }
        ServerState::Reconnect
    }

    pub fn failed(&mut self, now: Instant) {
        self.retry_after = (self.retry_after * 2).clamp(FIRST_RETRY, LAST_RETRY);
        self.retry_at = Some(now + self.retry_after);
    }

    pub fn recovered(&mut self) {
        *self = ServerWatch::default();
    }
}

/// True once the server answers and has a sink. Opening a stream before that would block WebRTC's
/// worker thread until it times out.
pub fn reconnect(factory: &PeerConnectionFactory) -> bool {
    factory.reinitialize_platform_adm()
        && usize::try_from(factory.playout_devices())
            .is_ok_and(|outputs| outputs > OUTPUTS_WITHOUT_SERVER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_with_a_sink_is_left_alone() {
        let mut watch = ServerWatch::default();
        assert_eq!(watch.observe(2, Instant::now()), ServerState::Present);
        assert!(!watch.is_lost());
    }

    #[test]
    fn a_lost_server_is_reconnected_at_once() {
        for outputs in [0, 1] {
            let mut watch = ServerWatch::default();
            assert_eq!(
                watch.observe(outputs, Instant::now()),
                ServerState::Reconnect
            );
            assert!(watch.is_lost());
        }
    }

    #[test]
    fn failed_reconnects_back_off_and_never_stop() {
        let mut now = Instant::now();
        let mut watch = ServerWatch::default();
        assert_eq!(watch.observe(1, now), ServerState::Reconnect);
        for seconds in [1, 2, 2, 2] {
            watch.failed(now);
            let due = now + Duration::from_secs(seconds);
            assert_eq!(
                watch.observe(1, due - Duration::from_millis(1)),
                ServerState::Waiting
            );
            assert_eq!(watch.observe(1, due), ServerState::Reconnect);
            now = due;
        }
    }

    #[test]
    fn devices_that_come_back_by_themselves_still_need_their_streams() {
        let now = Instant::now();
        let mut watch = ServerWatch::default();
        watch.observe(1, now);
        watch.failed(now);
        assert_eq!(watch.observe(3, now + FIRST_RETRY), ServerState::Reconnect);
        watch.recovered();
        assert_eq!(watch.observe(3, now + FIRST_RETRY), ServerState::Present);
    }

    #[test]
    fn a_second_loss_starts_over_without_a_delay() {
        let now = Instant::now();
        let mut watch = ServerWatch::default();
        watch.observe(1, now);
        watch.failed(now);
        watch.failed(now);
        watch.recovered();
        assert_eq!(watch.observe(1, now), ServerState::Reconnect);
        watch.failed(now);
        assert_eq!(watch.observe(1, now + FIRST_RETRY), ServerState::Reconnect);
    }
}
