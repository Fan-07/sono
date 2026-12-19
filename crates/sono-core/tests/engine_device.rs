//! Needs a real audio output: run with `cargo test -p sono-core -- --ignored`.
use sono_core::audio::Audio;
use sono_core::engine::Engine;

#[test]
#[ignore]
fn plays_seeks_pauses_and_taps_audio() {
    let engine = Engine::new(None).expect("an output device");
    assert!(engine.sample_rate >= 8000);
    let sr = 44100;
    let tone: Vec<f32> = (0..sr * 2)
        .map(|i| 0.2 * (i as f32 * 440.0 * std::f32::consts::TAU / sr as f32).sin())
        .collect();
    let p = engine
        .prepare_audio(&Audio::new(sr as u32, 1, tone))
        .unwrap();
    assert!((p.duration() - 2.0).abs() < 0.01);
    engine.set_volume(0.03);
    engine.load(p, true);
    std::thread::sleep(std::time::Duration::from_millis(400));
    let pos = engine.position();
    assert!(pos > 0.2 && pos < 0.8, "position {pos}");
    let w = engine.window(2048);
    assert_eq!(w.len(), 2048);
    assert!(w.iter().any(|&v| v.abs() > 0.05), "tap is silent");
    engine.pause();
    let held = engine.position();
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(engine.position(), held);
    engine.seek_to(1.9);
    engine.play();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(engine.is_finished() && !engine.is_playing());
    engine.play(); // replays from the start
    assert!(engine.is_playing() && engine.position() < 0.1);
    assert!(engine.error().is_none());
}
