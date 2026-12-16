// SPDX-License-Identifier: GPL-3.0-or-later
//! Length-prefixed IPC frame codec (4-byte little-endian length + UTF-8 JSON payload, max 1 MiB).

use std::io::{self, Read, Write};

use orlum_core::{Error, Result};

use crate::MAX_FRAME;

fn validate_incoming_len(len: u32) -> Result<usize> {
    if len == 0 {
        return Err(
            Error::invalid_params("frame length must be greater than zero")
                .with_reason(orlum_core::reason::EMPTY_FRAME),
        );
    }
    let len = len as usize;
    if len > MAX_FRAME {
        return Err(Error::invalid_params(format!(
            "frame length {len} exceeds maximum of {MAX_FRAME} bytes"
        ))
        .with_reason(orlum_core::reason::FRAME_TOO_LARGE));
    }
    Ok(len)
}

fn validate_outgoing_len(len: usize) -> Result<u32> {
    if len == 0 {
        return Err(Error::invalid_params("frame payload cannot be empty")
            .with_reason(orlum_core::reason::EMPTY_FRAME));
    }
    if len > MAX_FRAME {
        return Err(Error::invalid_params(format!(
            "frame length {len} exceeds maximum of {MAX_FRAME} bytes"
        ))
        .with_reason(orlum_core::reason::FRAME_TOO_LARGE));
    }
    Ok(len as u32)
}

/// Read one length-prefixed frame synchronously.
///
/// Returns `Ok(None)` on a clean EOF before any length-prefix byte is read.
/// Checks the length prefix before allocating the payload buffer.
pub fn read_frame<R: Read>(reader: &mut R) -> Result<Option<Vec<u8>>> {
    let mut header = [0u8; 4];
    let mut read = 0usize;
    while read < 4 {
        match reader.read(&mut header[read..]) {
            Ok(0) => {
                if read == 0 {
                    return Ok(None);
                }
                return Err(Error::device_io("connection closed mid-frame header")
                    .with_reason(orlum_core::reason::UNEXPECTED_EOF));
            }
            Ok(n) => read += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(
                    Error::device_io(format!("failed to read frame header: {e}")).with_source(e),
                );
            }
        }
    }

    let len = validate_incoming_len(u32::from_le_bytes(header))?;
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            Error::device_io("connection closed mid-frame")
                .with_reason(orlum_core::reason::UNEXPECTED_EOF)
        } else {
            Error::device_io(format!("failed to read frame payload: {e}")).with_source(e)
        }
    })?;
    Ok(Some(buf))
}

/// Write one length-prefixed frame synchronously.
///
/// Refuses payloads that are empty or exceed [`MAX_FRAME`] without writing to `writer`.
pub fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> Result<()> {
    let len = validate_outgoing_len(payload.len())?;
    writer
        .write_all(&len.to_le_bytes())
        .and_then(|()| writer.write_all(payload))
        .and_then(|()| writer.flush())
        .map_err(|e| Error::device_io(format!("failed to write frame: {e}")).with_source(e))
}

/// Read one length-prefixed frame asynchronously over a Tokio reader.
///
/// Returns `Ok(None)` on a clean EOF before any length-prefix byte is read.
/// Checks the length prefix before allocating the payload buffer.
#[cfg(feature = "tokio")]
pub async fn read_frame_async<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<Option<Vec<u8>>> {
    use tokio::io::AsyncReadExt;

    let mut header = [0u8; 4];
    let mut read = 0usize;
    while read < 4 {
        match reader.read(&mut header[read..]).await {
            Ok(0) => {
                if read == 0 {
                    return Ok(None);
                }
                return Err(Error::device_io("connection closed mid-frame header")
                    .with_reason(orlum_core::reason::UNEXPECTED_EOF));
            }
            Ok(n) => read += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(
                    Error::device_io(format!("failed to read frame header: {e}")).with_source(e),
                );
            }
        }
    }

    let len = validate_incoming_len(u32::from_le_bytes(header))?;
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).await.map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            Error::device_io("connection closed mid-frame")
                .with_reason(orlum_core::reason::UNEXPECTED_EOF)
        } else {
            Error::device_io(format!("failed to read frame payload: {e}")).with_source(e)
        }
    })?;
    Ok(Some(buf))
}

/// Write one length-prefixed frame asynchronously over a Tokio writer.
///
/// Refuses payloads that are empty or exceed [`MAX_FRAME`] without writing to `writer`.
#[cfg(feature = "tokio")]
pub async fn write_frame_async<W: tokio::io::AsyncWrite + Unpin>(
    writer: &mut W,
    payload: &[u8],
) -> Result<()> {
    use tokio::io::AsyncWriteExt;

    let len = validate_outgoing_len(payload.len())?;
    writer.write_all(&len.to_le_bytes()).await.map_err(|e| {
        Error::device_io(format!("failed to write frame header: {e}")).with_source(e)
    })?;
    writer.write_all(payload).await.map_err(|e| {
        Error::device_io(format!("failed to write frame payload: {e}")).with_source(e)
    })?;
    writer
        .flush()
        .await
        .map_err(|e| Error::device_io(format!("failed to flush frame: {e}")).with_source(e))
}
