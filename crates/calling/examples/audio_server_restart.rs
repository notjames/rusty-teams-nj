//! Plays and records silence and reconnects as a call does. Restart the sound server while it
//! runs. Pass "off" to see what happens without the reconnect.

#[cfg(target_os = "linux")]
fn main() {
    use std::time::Duration;

    use calling::audio_server::{ServerState, ServerWatch, reconnect};
    use calling::devices::{DeviceChoice, list_devices, select_input, select_output};
    use libwebrtc::peer_connection_factory::native::PeerConnectionFactoryExt;
    use tokio::time::Instant;

    let recovers = std::env::args().nth(1).as_deref() != Some("off");
    let factory = calling::devices::shared_factory();
    let choice = DeviceChoice::SystemDefault;
    let mut watch = ServerWatch::default();
    assert!(factory.acquire_platform_adm(), "no sound server");
    factory.set_adm_playout_enabled(true);
    factory.set_adm_recording_enabled(true);
    println!(
        "start: speaker {} microphone {}",
        select_output(&factory, &choice),
        select_input(&factory, &choice)
    );
    for second in 0..40 {
        let outputs = list_devices(&factory).outputs.len();
        let state = watch.observe(outputs, Instant::now());
        println!("{second}: outputs {outputs} {state:?}");
        if recovers && state == ServerState::Reconnect {
            let connected = reconnect(&factory);
            let speaker = connected && select_output(&factory, &choice);
            let microphone =
                connected && select_input(&factory, &choice) && factory.recording_is_initialized();
            println!("{second}: connected {connected} speaker {speaker} microphone {microphone}");
            if speaker {
                watch.recovered();
            } else {
                watch.failed(Instant::now());
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    factory.release_platform_adm();
}

#[cfg(not(target_os = "linux"))]
fn main() {}
