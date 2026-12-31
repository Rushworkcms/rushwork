//! Asks ClamAV about a file, over the protocol of its daemon: https://docs.clamav.net/manual/Usage/Scanning.html#clamd
//! Only a clear "OK" counts as clean.

use std::time::Duration;

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

/// Sending one piece, or waiting for the first connection.
const PIECE: Duration = Duration::from_secs(20);
/// Looking into a large file after the last piece has arrived.
const ANSWER: Duration = Duration::from_secs(5 * 60);
const LARGEST_PIECE: usize = 256 * 1024;
/// An answer is one short line.
const LONGEST_ANSWER: u64 = 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Clean,
    Infected,
    /// It goes over a limit of the scanner, for example with too many files inside.
    NotScannable,
}

/// The scanner does not answer, loads its lists, or says something unknown. The file waits.
#[derive(Debug, PartialEq, Eq)]
pub struct NoVerdict;

pub struct Scan {
    stream: TcpStream,
}

async fn within<T>(
    time: Duration,
    work: impl Future<Output = std::io::Result<T>>,
) -> Result<T, NoVerdict> {
    timeout(time, work)
        .await
        .map_err(|_| NoVerdict)?
        .map_err(|_| NoVerdict)
}

impl Scan {
    pub async fn start(address: &str) -> Result<Self, NoVerdict> {
        let mut stream = within(PIECE, TcpStream::connect(address)).await?;
        within(PIECE, stream.write_all(b"zINSTREAM\0")).await?;
        Ok(Self { stream })
    }

    pub async fn send(&mut self, bytes: &[u8]) -> Result<(), NoVerdict> {
        for piece in bytes.chunks(LARGEST_PIECE) {
            let length = u32::try_from(piece.len()).map_err(|_| NoVerdict)?;
            within(PIECE, self.stream.write_all(&length.to_be_bytes())).await?;
            within(PIECE, self.stream.write_all(piece)).await?;
        }
        Ok(())
    }

    pub async fn finish(mut self) -> Result<Verdict, NoVerdict> {
        within(PIECE, self.stream.write_all(&[0; 4])).await?;
        let mut answer = Vec::new();
        let mut limited = self.stream.take(LONGEST_ANSWER);
        within(ANSWER, limited.read_to_end(&mut answer)).await?;
        read(&answer)
    }
}

fn read(answer: &[u8]) -> Result<Verdict, NoVerdict> {
    let answer = answer.strip_suffix(b"\0").ok_or(NoVerdict)?;
    if answer.contains(&0) {
        return Err(NoVerdict);
    }
    if answer == b"stream: OK" {
        return Ok(Verdict::Clean);
    }
    let found = answer
        .strip_prefix(b"stream: ")
        .and_then(|rest| rest.strip_suffix(b" FOUND"))
        .ok_or(NoVerdict)?;
    // With `AlertExceedsMax`, going over a limit is reported like a virus.
    if found.starts_with(b"Heuristics.Limits.Exceeded") {
        return Ok(Verdict::NotScannable);
    }
    Ok(Verdict::Infected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_answer_counts() {
        assert_eq!(read(b"stream: OK\0"), Ok(Verdict::Clean));
        let found = b"stream: Win.Test.EICAR_HDB-1 FOUND\0";
        assert_eq!(read(found), Ok(Verdict::Infected));
        let large = b"stream: Heuristics.Limits.Exceeded.MaxFiles FOUND\0";
        assert_eq!(read(large), Ok(Verdict::NotScannable));
        for unclear in [
            &b""[..],
            b"\0",
            b"stream: OK",
            b"stream: ok\0",
            b"INSTREAM size limit exceeded. ERROR\0",
            b"stream: OK\0stream: X FOUND\0",
            b"stream: Can't allocate memory ERROR\0",
        ] {
            assert_eq!(read(unclear), Err(NoVerdict), "{unclear:?}");
        }
    }
}
