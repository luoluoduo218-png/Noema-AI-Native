use super::*;

// Test both presentation order and the actual pixels. A static stretch alone
// cannot reveal a one-frame offset, so keep moving samples on both sides.
#[test]
fn seek_preserves_absolute_frames_and_rejects_changed_movie() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let mut cmd = ffmpeg(dir);
    if cmd.get_program() == "ffmpeg" && Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let file = dir.join("movie.mp4");
    assert!(cmd
        .args([
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=96x64:rate=24:duration=30",
            "-vf",
            "select=not(between(n\\,100\\,140)),fps=24:round=near",
            "-c:v",
            "libx264",
            "-bf",
            "3",
            "-g",
            "250",
            "movie.mp4"
        ])
        .status()
        .unwrap()
        .success());
    let state = json!({"video":file,"movie_hash":digest(&file).unwrap(),"fps":24});
    let mut image = Pixmap::new(96, 64).unwrap();
    let frames = [0, 24, 99, 100, 140, 141, 249, 250, 251, 719];
    let mut reference = BTreeMap::new();
    decode_selected(dir, &frames, None, &mut image, &mut |i, p| {
        reference.insert(i, p.data().to_vec());
        Ok(())
    })
    .unwrap();
    // Lossy encoding can vary across repeated frames. Compare each decoded
    // frame to its own ordinal reference, including both ends of the hold.
    assert_ne!(reference[&140], reference[&141]);
    let mut compare = |i, p: &Pixmap| {
        assert!(reference[&i] == p.data(), "wrong frame at {i}");
        Ok(())
    };
    // Exercise seeking without an automatic fallback hiding a broken filter.
    for range in [&frames[1..6], &frames[6..9], &frames[9..]] {
        decode_selected(dir, range, Some(24), &mut image, &mut compare).unwrap();
    }
    for fps in [24, 30] {
        selected(dir, &state, fps, vec![0, 24, 719], &mut image, &mut compare).unwrap();
    }
    fs::write(&file, b"changed").unwrap();
    assert!(selected(dir, &state, 24, vec![24], &mut image, &mut compare).is_err());
}
