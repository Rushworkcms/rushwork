//! How long a video or a sound takes, and a still picture of a video. FFmpeg finds that out, in a service of its own.
//!
//! FFmpeg reads formats that are hard to read safely, and new holes are found in it all the time. So it never runs beside
//! the worker, which holds the keys to everything. The service gets one file, has no secret, and needs no network but the
//! one the worker calls it on. The words that FFmpeg gets here are fixed. No name and no text of a person is among them.

use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use anyhow::Context;
use axum::{
    Json, Router,
    body::Body,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::{fs, io::AsyncWriteExt, process::Command, sync::Semaphore, time::timeout};
use url::Url;
use uuid::Uuid;

use super::service::PROBE_PATIENCE;

/// A still is at most 1280 pixels wide.
const LARGEST_STILL: usize = 4 * 1024 * 1024;
const LARGEST_ANSWER: usize = 6 * 1024 * 1024;
/// For each of the two programs.
const PROGRAM_TIME: Duration = Duration::from_secs(45);
const MOST_PRINTED: u64 = 64 * 1024;
/// A day. More is a mistake in the file.
const LONGEST: f64 = 86_400.0;

#[derive(Default, Serialize, Deserialize)]
struct Answer {
    seconds: Option<i32>,
    width: Option<i32>,
    height: Option<i32>,
    /// A JPEG, in Base64.
    still: Option<String>,
}

pub struct Facts {
    pub seconds: Option<i32>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub still: Option<Vec<u8>>,
}

/// Sends a file on to the service. `None` when it does not know, or does not answer. The answer is not trusted either.
pub async fn ask(service: &Url, file: reqwest::Response, bytes: i64) -> Option<Facts> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .timeout(PROBE_PATIENCE)
        .build()
        .ok()?;
    let sent = client
        .post(service.join("look").ok()?)
        .header(header::CONTENT_LENGTH, bytes)
        .body(reqwest::Body::from(file))
        .send()
        .await;
    let mut answer = match sent {
        Ok(answer) if answer.status() == StatusCode::OK => answer,
        Ok(answer) => {
            tracing::warn!(status = %answer.status(), "The service for videos did not take a file");
            return None;
        }
        Err(_) => {
            tracing::warn!("The service for videos did not answer");
            return None;
        }
    };
    let mut text = Vec::new();
    while let Some(chunk) = answer.chunk().await.ok()? {
        text.extend_from_slice(&chunk);
        if text.len() > LARGEST_ANSWER {
            return None;
        }
    }
    let answer: Answer = serde_json::from_slice(&text).ok()?;
    let side = |side: &i32| (1..=16_000).contains(side);
    Some(Facts {
        seconds: answer.seconds.filter(|seconds| *seconds >= 0),
        width: answer.width.filter(side),
        height: answer.height.filter(side),
        still: answer.still.and_then(|still| STANDARD.decode(still).ok()),
    })
}

struct Bench {
    folder: PathBuf,
    most_bytes: u64,
    /// One file at a time, so the disk never holds two.
    turn: Semaphore,
}

/// `rushwork probe`. Runs until it is stopped.
pub async fn serve(
    listen: SocketAddr,
    folder: PathBuf,
    most_bytes: u64,
    stop: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    empty(&folder).await.with_context(|| {
        format!(
            "Cannot empty the folder {}. It must exist, and it must belong to this service alone",
            folder.display()
        )
    })?;
    let listener = tokio::net::TcpListener::bind(listen).await?;
    let bench = Arc::new(Bench {
        folder,
        most_bytes,
        turn: Semaphore::new(1),
    });
    let routes = routes(bench);
    tracing::info!(address = %listen, "The service for videos is ready");
    axum::serve(listener, routes)
        .with_graceful_shutdown(stop)
        .await?;
    Ok(())
}

fn routes(bench: Arc<Bench>) -> Router {
    Router::new()
        .route("/health", get(async || StatusCode::NO_CONTENT))
        .route("/look", post(look))
        .with_state(bench)
}

/// What an earlier run left when it was stopped halfway. Only folders that this service made, by their name.
async fn empty(folder: &Path) -> std::io::Result<()> {
    let mut inside = fs::read_dir(folder).await?;
    while let Some(old) = inside.next_entry().await? {
        let own = old
            .file_name()
            .to_str()
            .is_some_and(|name| Uuid::parse_str(name).is_ok());
        if own {
            fs::remove_dir_all(old.path()).await?;
        }
    }
    Ok(())
}

async fn look(
    State(bench): State<Arc<Bench>>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<Answer>, StatusCode> {
    let length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<u64>().ok())
        .ok_or(StatusCode::LENGTH_REQUIRED)?;
    if length > bench.most_bytes {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    // On its own, because this function ends without a word when the worker goes away, and the file has to go all the same.
    let work = tokio::spawn(async move {
        let _turn = bench
            .turn
            .acquire()
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let folder = bench.folder.join(Uuid::now_v7().to_string());
        fs::create_dir(&folder)
            .await
            .map_err(|_| StatusCode::INSUFFICIENT_STORAGE)?;
        let answer = in_folder(&folder, body, length).await;
        if fs::remove_dir_all(&folder).await.is_err() {
            tracing::error!("A file could not be removed");
        }
        answer
    });
    let answer = work.await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    answer.map(Json)
}

async fn in_folder(folder: &Path, body: Body, length: u64) -> Result<Answer, StatusCode> {
    let place = folder.join("file");
    let full = |_| StatusCode::INSUFFICIENT_STORAGE;
    let mut file = fs::File::create_new(&place).await.map_err(full)?;
    let (mut pieces, mut written) = (body.into_data_stream(), 0u64);
    while let Some(piece) = pieces.next().await {
        let piece = piece.map_err(|_| StatusCode::BAD_REQUEST)?;
        written += u64::try_from(piece.len()).unwrap_or(u64::MAX);
        if written > length {
            return Err(StatusCode::BAD_REQUEST);
        }
        file.write_all(&piece).await.map_err(full)?;
    }
    file.flush().await.map_err(full)?;
    drop(file);
    if written != length {
        return Err(StatusCode::BAD_REQUEST);
    }
    let facts = facts(folder).await.unwrap_or_default();
    let still = match facts.width {
        Some(_) => still(folder, facts.seconds.unwrap_or(0)).await,
        None => None,
    };
    Ok(Answer { still, ..facts })
}

/// What the still picture may be made from.
const VIDEO_AND_SOUND: &str = "h264,hevc,vp8,vp9,libvpx,libvpx-vp9,av1,libdav1d,libaom-av1,mpeg4,aac,mp3,mp3float,opus,libopus,vorbis,libvorbis,flac,pcm_s16le,pcm_s24le,pcm_f32le";
/// What else stands beside it in many files: subtitles, covers and other sound. ffprobe gives up on the whole file
/// when it may not open one track.
const BESIDE_IT: &str = "mov_text,subrip,srt,ass,ssa,webvtt,dvdsub,pgssub,mjpeg,png,alac,ac3,ac3_fixed,eac3,dca,mp2,mp2float,pcm_s16be,pcm_s24be,pcm_s32le,pcm_u8";

/// What FFmpeg may open and read. A list of files on other computers is a video too, for a program without these words.
fn guarded(program: &str, folder: &Path, codecs: &str) -> Command {
    let mut command = Command::new(program);
    command
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .current_dir(folder)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .args(["-v", "quiet", "-hide_banner"])
        .args(["-max_alloc", "536870912"])
        .args(["-protocol_whitelist", "file"])
        .args(["-format_whitelist", "mov,mp4,m4a,matroska,webm,mp3,ogg,wav"])
        .args(["-codec_whitelist", codecs]);
    command
}

#[derive(Deserialize)]
struct Printed {
    format: Option<Length>,
    #[serde(default)]
    streams: Vec<Track>,
}

#[derive(Deserialize)]
struct Length {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct Track {
    codec_type: Option<String>,
    width: Option<i32>,
    height: Option<i32>,
    #[serde(default)]
    disposition: Role,
    #[serde(default)]
    side_data_list: Vec<Turned>,
}

#[derive(Default, Deserialize)]
struct Role {
    /// 1 for the cover of a song or a film, which is a video track of one picture.
    #[serde(default)]
    attached_pic: i32,
}

#[derive(Deserialize)]
struct Turned {
    rotation: Option<f64>,
}

fn read(printed: &[u8]) -> Option<Answer> {
    let printed: Printed = serde_json::from_slice(printed).ok()?;
    let seconds = printed.format.and_then(|format| format.duration);
    let seconds: Option<f64> = seconds.and_then(|seconds| seconds.parse().ok());
    let seconds = seconds.filter(|seconds| (0.0..=LONGEST).contains(seconds));
    let video = printed.streams.into_iter().find(|track| {
        track.codec_type.as_deref() == Some("video") && track.disposition.attached_pic == 0
    });
    let turned = video.as_ref().is_some_and(|video| {
        let mut turns = video.side_data_list.iter().filter_map(|side| side.rotation);
        turns.any(|turn| (turn.abs() - 90.0).abs() < 1.0 || (turn.abs() - 270.0).abs() < 1.0)
    });
    let (width, height) = video.map_or((None, None), |video| (video.width, video.height));
    let (width, height) = if turned {
        (height, width)
    } else {
        (width, height)
    };
    Some(Answer {
        // At most a day, so nothing is cut off.
        #[allow(clippy::cast_possible_truncation)]
        seconds: seconds.map(|seconds| seconds.round() as i32),
        width,
        height,
        still: None,
    })
}

async fn facts(folder: &Path) -> Option<Answer> {
    let codecs = format!("{VIDEO_AND_SOUND},{BESIDE_IT}");
    let mut command = guarded("ffprobe", folder, &codecs);
    command
        .args(["-of", "json", "-show_entries"])
        .arg("format=duration:stream=codec_type,width,height:stream_disposition=attached_pic:stream_side_data=rotation")
        .args(["-i", "file:file"])
        .stdout(Stdio::piped());
    let work = async {
        use tokio::io::AsyncReadExt;
        let mut child = command.spawn().ok()?;
        let mut printed = Vec::new();
        let out = child.stdout.take()?;
        out.take(MOST_PRINTED)
            .read_to_end(&mut printed)
            .await
            .ok()?;
        child.wait().await.ok()?.success().then_some(printed)
    };
    read(&timeout(PROGRAM_TIME, work).await.ok()??)
}

/// A picture from the first part of the video. The very first one is often black.
async fn still(folder: &Path, seconds: i32) -> Option<String> {
    let at = (f64::from(seconds) / 10.0).min(10.0);
    let mut command = guarded("ffmpeg", folder, VIDEO_AND_SOUND);
    command
        .args(["-nostdin", "-threads", "2", "-max_pixels", "50000000"])
        .args(["-ss", &format!("{at:.1}")])
        .args(["-i", "file:file", "-map", "0:V:0", "-an", "-sn", "-dn"])
        .args(["-frames:v", "1", "-vf", "scale=w='min(1280,iw)':h=-2"])
        .args(["-pix_fmt", "yuvj420p", "-c:v", "mjpeg", "-q:v", "3"])
        .args(["-f", "image2", "-update", "1", "file:still"])
        .stdout(Stdio::null());
    let work = async { command.status().await.ok()?.success().then_some(()) };
    timeout(PROGRAM_TIME, work).await.ok()??;
    let place = folder.join("still");
    let size = fs::metadata(&place).await.ok()?.len();
    if usize::try_from(size).ok()? > LARGEST_STILL {
        return None;
    }
    Some(STANDARD.encode(fs::read(&place).await.ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_video_stands_upright_and_nonsense_is_left_out() {
        let answer = read(
            br#"{"format":{"duration":"83.6"},"streams":[{"codec_type":"audio"},
               {"codec_type":"video","width":1920,"height":1080,"side_data_list":[{"rotation":-90}]}]}"#,
        )
        .unwrap();
        assert_eq!(answer.seconds, Some(84));
        assert_eq!((answer.width, answer.height), (Some(1080), Some(1920)));
        for duration in ["NaN", "-1", "1e300", "x"] {
            let text = format!(r#"{{"format":{{"duration":"{duration}"}}}}"#);
            assert_eq!(read(text.as_bytes()).unwrap().seconds, None);
        }
        assert!(read(b"nothing").is_none());
    }

    #[test]
    fn a_cover_is_no_video() {
        let song = br#"{"format":{"duration":"3.0"},"streams":[{"codec_type":"audio"},
               {"codec_type":"video","width":100,"height":100,"disposition":{"attached_pic":1}}]}"#;
        let answer = read(song).unwrap();
        assert_eq!((answer.seconds, answer.width), (Some(3), None));
    }

    #[tokio::test]
    async fn a_worker_that_goes_away_leaves_no_file_behind() {
        let folder = std::env::temp_dir().join(Uuid::now_v7().to_string());
        fs::create_dir(&folder).await.unwrap();
        let bench = Arc::new(Bench {
            folder: folder.clone(),
            most_bytes: 100,
            turn: Semaphore::new(1),
        });
        let (sender, receiver) = tokio::sync::oneshot::channel::<()>();
        let body = futures_util::stream::once(async { Ok::<_, std::io::Error>("first") }).chain(
            futures_util::stream::once(async {
                let _ = receiver.await;
                Err(std::io::Error::other("gone"))
            }),
        );
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_LENGTH, 100.into());
        let count = || std::fs::read_dir(&folder).unwrap().count();
        let asked = tokio::spawn(look(State(bench), headers, Body::from_stream(body)));
        let within = Duration::from_secs(10);
        timeout(within, async {
            while count() == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        asked.abort();
        assert!(asked.await.is_err_and(|end| end.is_cancelled()));
        drop(sender);
        timeout(within, async {
            while count() > 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        fs::remove_dir(&folder).await.unwrap();
    }

    /// Needs FFmpeg. In the container it always runs with the version that is used there.
    #[tokio::test]
    #[ignore = "needs FFmpeg"]
    async fn a_real_video_gives_a_still_and_a_list_of_files_gives_nothing() {
        let folder = std::env::temp_dir().join(Uuid::now_v7().to_string());
        fs::create_dir(&folder).await.unwrap();
        let made = Command::new("ffmpeg")
            .current_dir(&folder)
            .args(["-v", "error", "-f", "lavfi", "-i", "testsrc=s=640x360:d=3"])
            .args([
                "-c:v", "libx264", "-pix_fmt", "yuv420p", "-f", "mp4", "film",
            ])
            .status()
            .await
            .unwrap();
        assert!(made.success());
        let bench = Arc::new(Bench {
            folder: folder.clone(),
            most_bytes: 10_000_000,
            turn: Semaphore::new(1),
        });
        let film = fs::read(folder.join("film")).await.unwrap();
        let send = async |bytes: Vec<u8>| {
            let mut headers = HeaderMap::new();
            headers.insert(header::CONTENT_LENGTH, bytes.len().into());
            look(State(bench.clone()), headers, bytes.into())
                .await
                .unwrap()
                .0
        };
        let answer = send(film.clone()).await;
        assert_eq!(answer.seconds, Some(3));
        assert_eq!((answer.width, answer.height), (Some(640), Some(360)));
        let still = STANDARD.decode(answer.still.unwrap()).unwrap();
        assert!(still.starts_with(b"\xFF\xD8\xFF"));

        // Tracks that nobody looks at cost nothing of what is known about the rest.
        let lines = "1\n00:00:00,000 --> 00:00:02,000\nHello\n";
        fs::write(folder.join("lines.srt"), lines).await.unwrap();
        let more = [
            "-v error -i film -f lavfi -i sine=d=3 -i lines.srt -map 0 -map 1 -map 2 -c:v copy -c:a ac3 -c:s mov_text -f mp4 full",
            "-v error -f lavfi -i sine=d=3 -f lavfi -i testsrc=s=300x300 -frames:v 1 -c:a libmp3lame -c:v mjpeg -disposition:v attached_pic -f mp3 song",
        ];
        for words in more {
            let made = Command::new("ffmpeg")
                .current_dir(&folder)
                .args(words.split(' '))
                .status();
            assert!(made.await.unwrap().success(), "{words}");
        }
        let full = send(fs::read(folder.join("full")).await.unwrap()).await;
        assert_eq!((full.seconds, full.width), (Some(3), Some(640)));
        assert!(full.still.is_some());
        let song = send(fs::read(folder.join("song")).await.unwrap()).await;
        assert_eq!((song.seconds, song.width), (Some(3), None));
        assert!(song.still.is_none());

        // A playlist that points to a file beside it. Without the lists of what may be read, this would open it.
        let list = b"#EXTM3U\n#EXT-X-TARGETDURATION:3\n#EXTINF:3,\nfile:../film\n#EXT-X-ENDLIST\n";
        for bytes in [
            &list[..],
            b"ffconcat version 1.0\nfile ../film\n",
            &film[..200],
        ] {
            let answer = send(bytes.to_vec()).await;
            assert!(answer.still.is_none() && answer.width.is_none());
        }
        let left = std::fs::read_dir(&folder).unwrap().count();
        assert_eq!(left, 4, "only what this test made stays");
        fs::remove_dir_all(&folder).await.unwrap();
    }
}
