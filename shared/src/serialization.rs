//! Serialization utilities for network messages

use crate::protocol::{Message, PacketHeader, PacketFlags, ChannelId, MAX_PACKET_SIZE, PROTOCOL_VERSION, MAGIC_BYTES};
use crate::types::*;
use bytes::{BytesMut, BufMut, Buf};
use bincode::{Encode, Decode, config::standard};
use anyhow::{Result, Context};
use std::io::Cursor;

/// Serialization configuration
const BINCODE_CONFIG: bincode::config::Configuration<()> = standard()
    .with_fixed_int_encoding()
    .with_big_endian();

/// Serialize a message to bytes using bincode
pub fn serialize_message<T: Encode>(msg: &T) -> Result<Vec<u8>> {
    bincode::encode_to_vec(msg, BINCODE_CONFIG)
        .context("Failed to serialize message")
}

/// Deserialize bytes to a message
pub fn deserialize_message<T: Decode<()>>(data: &[u8]) -> Result<T> {
    let (msg, _) = bincode::decode_from_slice(data, BINCODE_CONFIG)
        .context("Failed to deserialize message")?;
    Ok(msg)
}

/// Serialize any protocol message
pub fn serialize_protocol_message(msg: &Message) -> Result<Vec<u8>> {
    serialize_message(msg)
}

/// Deserialize any protocol message
pub fn deserialize_protocol_message(data: &[u8]) -> Result<Message> {
    deserialize_message(data)
}

/// Packet writer for building network packets
pub struct PacketWriter {
    buffer: BytesMut,
    sequence: u32,
}

impl PacketWriter {
    pub fn new(initial_sequence: u32) -> Self {
        Self {
            buffer: BytesMut::with_capacity(MAX_PACKET_SIZE),
            sequence: initial_sequence,
        }
    }

    /// Write a message to a packet with header
    pub fn write_message<T: Encode>(&mut self, msg: &T, channel: ChannelId, flags: PacketFlags) -> Result<Vec<u8>> {
        let payload = serialize_message(msg)?;

        if payload.len() > MAX_PACKET_SIZE - 32 {
            anyhow::bail!("Message too large for packet");
        }

        let header = PacketHeader {
            magic: MAGIC_BYTES,
            protocol_version: PROTOCOL_VERSION,
            sequence: self.sequence,
            timestamp: current_timestamp_ms(),
            payload_size: payload.len() as u32,
            flags: flags | if channel.is_reliable() { PacketFlags::RELIABLE } else { PacketFlags::NONE }
                | if channel.is_ordered() { PacketFlags::ORDERED } else { PacketFlags::NONE },
        };

        self.sequence = self.sequence.wrapping_add(1);

        // Write header
        let header_bytes = serialize_message(&header)?;
        self.buffer.put_slice(&header_bytes);
        self.buffer.put_slice(&payload);

        Ok(self.buffer.split().to_vec())
    }

    /// Write multiple messages in a single packet (coalescing)
    pub fn write_messages(&mut self, messages: &[(Box<dyn ErasedSerialize>, ChannelId, PacketFlags)]) -> Result<Vec<u8>> {
        // For simplicity, just write each in separate packets for now
        // In production, you'd coalesce small messages
        if messages.len() == 1 {
            return self.write_message(&messages[0].0, messages[0].1, messages[0].2);
        }
        anyhow::bail!("Coalescing not yet implemented")
    }

    pub fn sequence(&self) -> u32 {
        self.sequence
    }
}

/// Trait for type-erased serialization
pub trait ErasedSerialize {
    fn encode(&self) -> Result<Vec<u8>>;
}

impl<T: Encode> ErasedSerialize for T {
    fn encode(&self) -> Result<Vec<u8>> {
        serialize_message(self)
    }
}

/// Packet reader for parsing network packets
pub struct PacketReader {
    buffer: BytesMut,
}

impl PacketReader {
    pub fn new() -> Self {
        Self {
            buffer: BytesMut::new(),
        }
    }

    /// Feed data into the reader
    pub fn feed(&mut self, data: &[u8]) {
        self.buffer.put_slice(data);
    }

    /// Try to read a complete packet
    pub fn try_read_packet(&mut self) -> Result<Option<(PacketHeader, Vec<u8>)>> {
        if self.buffer.len() < 32 { // Minimum header size
            return Ok(None);
        }

        // Peek at header to get payload size
        let header = deserialize_message::<PacketHeader>(&self.buffer[..32.min(self.buffer.len())])?;

        if !header.validate() {
            anyhow::bail!("Invalid packet magic or version");
        }

        let total_size = 32 + header.payload_size as usize;
        if self.buffer.len() < total_size {
            return Ok(None); // Incomplete packet
        }

        // Extract full packet
        let packet_data = self.buffer.split_to(total_size);
        let payload = packet_data[32..].to_vec();

        Ok(Some((header, payload)))
    }

    /// Read all complete packets
    pub fn read_packets(&mut self) -> Result<Vec<(PacketHeader, Vec<u8>)>> {
        let mut packets = Vec::new();
        while let Some(packet) = self.try_read_packet()? {
            packets.push(packet);
        }
        Ok(packets)
    }
}

/// Compression utilities
pub mod compression {
    use anyhow::Result;

    /// Compress data using LZ4
    pub fn compress(data: &[u8]) -> Result<Vec<u8>> {
        let mut encoder = lz4_flex::block::compress_prepend_size(data);
        Ok(encoder)
    }

    /// Decompress LZ4 data
    pub fn decompress(data: &[u8]) -> Result<Vec<u8>> {
        let decompressed = lz4_flex::block::decompress_size_prepended(data)
            .context("LZ4 decompression failed")?;
        Ok(decompressed)
    }
}

/// Encryption utilities (placeholder for DTLS/TLS)
pub mod encryption {
    use anyhow::Result;

    /// Encrypt packet payload
    pub fn encrypt(_data: &[u8], _key: &[u8]) -> Result<Vec<u8>> {
        // TODO: Implement DTLS or Noise protocol
        // For now, return data as-is
        Ok(_data.to_vec())
    }

    /// Decrypt packet payload
    pub fn decrypt(_data: &[u8], _key: &[u8]) -> Result<Vec<u8>> {
        // TODO: Implement DTLS or Noise protocol
        Ok(_data.to_vec())
    }
}

/// Calculate checksum for data integrity
pub fn calculate_checksum(data: &[u8]) -> String {
    use sha2::{Sha256, Digest};
    let mut hasher = Sha256::new();
    hasher.update(data);
    format!("{:x}", hasher.finalize())
}

/// Verify checksum
pub fn verify_checksum(data: &[u8], expected: &str) -> bool {
    calculate_checksum(data) == expected
}

fn current_timestamp_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}