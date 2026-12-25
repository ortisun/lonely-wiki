//! The numbers, the texts and the frames that cross a connection of a session, as `lib0` reads
//! and writes them for `y-protocols`.
//!
//! A number of the wire is seven bits a byte, the lowest first. `lib0` adds them up as a
//! JavaScript number, so what it reads is a double: exact up to 2^53, rounded after that, and
//! `Infinity` or `NaN` for a number of 148 bytes or more. [`Reader::uint`] adds them up the same
//! way, so that a message which only a broken or hostile browser sends is read here as the
//! Node server reads it. One case is not ported on purpose, and [`finite`] says why.

/// The kind of a frame that carries the text: `messageSync` of `y-protocols`.
pub const SYNC: f64 = 0.0;
/// The kind of a frame that carries who is here and where each cursor is.
pub const AWARENESS: f64 = 1.0;
/// The first step of the greeting: the state vector of who asks.
pub const STEP_1: u64 = 0;
/// The second step of the greeting: what the other side lacks.
pub const STEP_2: u64 = 1;
/// What someone wrote, as it happens.
pub const UPDATE: u64 = 2;

/// `Number.MAX_SAFE_INTEGER`.
const MAX_SAFE: f64 = 9_007_199_254_740_991.0;

/// Why a message is not read: what `lib0` throws, or what `JSON.parse` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Broken(pub &'static str);

impl std::fmt::Display for Broken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

/// The bytes of a message, read from the first to the last: a `Decoder` of `lib0`.
#[derive(Debug)]
pub struct Reader<'a> {
    bytes: &'a [u8],
    /// Where the next byte is. `None` after a length that was not a number: `lib0` then has
    /// `NaN` for its place, and nothing more is read.
    at: Option<usize>,
}

impl<'a> Reader<'a> {
    /// A reader at the first byte.
    #[must_use]
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: Some(0) }
    }

    /// `decoding.readVarUint`. The sum is made in doubles as JavaScript makes it, so a number
    /// past 2^53 is the double that `lib0` gets, and one of 148 bytes is `Infinity` or `NaN`.
    ///
    /// # Errors
    /// When the bytes end inside the number, and when the number passes 2^53 and goes on.
    pub fn uint(&mut self) -> Result<f64, Broken> {
        let (mut number, mut scale) = (0.0_f64, 1.0_f64);
        let mut at = self.at.ok_or(Broken("Unexpected end of array"))?;
        while let Some(byte) = self.bytes.get(at) {
            at += 1;
            number += f64::from(byte & 0x7f) * scale;
            scale *= 128.0;
            if *byte < 0x80 {
                self.at = Some(at);
                return Ok(number);
            }
            if number > MAX_SAFE {
                self.at = Some(at);
                return Err(Broken("Integer out of Range"));
            }
        }
        self.at = Some(at);
        Err(Broken("Unexpected end of array"))
    }

    /// `decoding.readVarUint8Array`: a length, and that many bytes.
    ///
    /// # Errors
    /// When the length is not read, and when the message has fewer bytes than it says. The
    /// Node server reads past the end of a message when the memory that holds it goes on, and
    /// fails only at the end of that memory: here the message ends where it ends.
    pub fn buffer(&mut self) -> Result<&'a [u8], Broken> {
        let length = self.uint()?;
        let at = self.at.ok_or(Broken("Unexpected end of array"))?;
        if length.is_nan() {
            // `new Uint8Array(buffer, offset, NaN)` is empty, and the place becomes `NaN`.
            self.at = None;
            return Ok(&[]);
        }
        let left = self.bytes.len() - at;
        #[allow(clippy::cast_precision_loss, reason = "a message is far shorter than 2^53 bytes")]
        if length > left as f64 {
            return Err(Broken("Invalid typed array length"));
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number from 0 to the length of the message")]
        let end = at + length as usize;
        self.at = Some(end);
        Ok(&self.bytes[at..end])
    }

    /// `decoding.readVarString`: the decoder of `lib0` refuses what is not UTF-8, and keeps a
    /// byte order mark as a character.
    ///
    /// # Errors
    /// As [`Reader::buffer`], and when the bytes are not UTF-8.
    pub fn string(&mut self) -> Result<&'a str, Broken> {
        std::str::from_utf8(self.buffer()?).map_err(|_| Broken("The encoded data was not valid."))
    }
}

/// A number that the wiki sends back. `lib0` writes `Infinity` for ever: the loop of
/// `encoding.writeVarUint` divides it by 128 until it is under 128, which never comes, and the
/// Node server stops answering everyone while its memory fills. So this one number is refused
/// here where the Node server takes it: the connection that sent it is closed as broken.
///
/// # Errors
/// When the number is `Infinity`.
pub fn finite(number: f64) -> Result<f64, Broken> {
    if number.is_infinite() { Err(Broken("A number that is never written")) } else { Ok(number) }
}

/// `encoding.writeVarUint` for a number that [`Reader::uint`] read, which is whole, or `NaN`,
/// which `lib0` writes as 0.
pub fn put_uint(out: &mut Vec<u8>, number: f64) {
    let mut number = if number.is_finite() { number } else { 0.0 };
    while number > 127.0 {
        // `BITS7 & num` of JavaScript: the seven lowest bits of the whole number.
        out.push(0x80 | low_bits(number));
        number = (number / 128.0).floor();
    }
    out.push(low_bits(number));
}

/// The seven lowest bits of a whole number held in a double.
fn low_bits(number: f64) -> u8 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "the rest of a division by 128 is from 0 to 127")]
    let bits = (number % 128.0) as u8;
    bits
}

/// `encoding.writeVarUint` for a length.
pub fn put_length(out: &mut Vec<u8>, mut length: usize) {
    while length > 0x7f {
        out.push(0x80 | (length & 0x7f).to_le_bytes()[0]);
        length >>= 7;
    }
    out.push(length.to_le_bytes()[0]);
}

/// `encoding.writeVarUint8Array`, and `encoding.writeVarString` for a text.
pub fn put_buffer(out: &mut Vec<u8>, bytes: &[u8]) {
    put_length(out, bytes.len());
    out.extend_from_slice(bytes);
}

/// A frame of the text: the kind, the step, and the bytes of the step. It is
/// `frame(SYNC, writeSyncStep1)`, `writeSyncStep2` and `writeUpdate` of `together.ts`.
#[must_use]
pub fn sync_frame(step: u64, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 8);
    out.push(0);
    put_length(&mut out, usize::try_from(step).unwrap_or(0));
    put_buffer(&mut out, payload);
    out
}

/// A frame of the cursors, around an update of `encodeAwarenessUpdate`.
#[must_use]
pub fn awareness_frame(update: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(update.len() + 8);
    out.push(1);
    put_buffer(&mut out, update);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8]) -> Result<f64, Broken> {
        Reader::new(bytes).uint()
    }

    fn padded(zeros: usize, last: u8) -> Vec<u8> {
        let mut bytes = vec![0x80; zeros];
        bytes.push(last);
        bytes
    }

    #[test]
    fn reads_a_number_as_lib0_does() {
        // What `decoding.readVarUint` of lib0 0.2.121 answers for the same bytes, run in Node 26.
        assert_eq!(read(&[0]), Ok(0.0));
        assert_eq!(read(&[0x80, 0x00]), Ok(0.0));
        assert_eq!(read(&[0xac, 0x02]), Ok(300.0));
        assert_eq!(read(&[255, 255, 255, 255, 255, 255, 255, 0x0f]), Ok(9_007_199_254_740_991.0));
        assert_eq!(read(&[255, 255, 255, 255, 255, 255, 255, 0x7f]), Ok(72_057_594_037_927_940.0));
        assert_eq!(read(&[128, 128, 128, 128, 128, 128, 128, 128, 0x7f]), Ok(9_151_314_442_816_848_000.0));
        assert_eq!(read(&[255, 255, 255, 255, 255, 255, 255, 255, 0x7f]), Err(Broken("Integer out of Range")));
        assert_eq!(read(&padded(100, 1)), Ok(5.260_135_901_548_374e210));
        assert_eq!(read(&padded(146, 1)), Ok(4.494_232_837_155_79e307));
        assert_eq!(read(&padded(147, 1)), Ok(f64::INFINITY));
        assert!(read(&padded(147, 0)).is_ok_and(f64::is_nan));
        assert_eq!(read(&[]), Err(Broken("Unexpected end of array")));
        assert_eq!(read(&[0x80]), Err(Broken("Unexpected end of array")));
    }

    #[test]
    fn writes_a_number_as_lib0_does() {
        let written = |number: f64| {
            let mut out = Vec::new();
            put_uint(&mut out, number);
            out
        };
        assert_eq!(written(0.0), [0]);
        assert_eq!(written(127.0), [127]);
        assert_eq!(written(300.0), [0xac, 0x02]);
        assert_eq!(written(4_294_967_296.0 + 5.0), [0x85, 0x80, 0x80, 0x80, 0x10]);
        // 2^60, which is past what a JavaScript number holds exactly: `808080808080808010`.
        assert_eq!(written(1_152_921_504_606_846_976.0), [0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x10]);
        assert_eq!(written(2.0_f64.powi(700)).len(), 101);
        assert_eq!(written(f64::NAN), [0]);
        assert!(finite(f64::INFINITY).is_err());
        assert_eq!(finite(7.0), Ok(7.0));
        // What is read is written back as the same bytes, when it was written the short way.
        for bytes in [vec![0], vec![0xff, 0x7f], vec![255, 255, 255, 255, 255, 255, 255, 0x0f], padded(100, 1)] {
            assert_eq!(written(read(&bytes).unwrap_or(f64::NAN)), bytes);
        }
    }

    #[test]
    fn reads_the_bytes_that_a_length_names_and_no_more() {
        let mut reader = Reader::new(&[2, 7, 8, 1, 0xc3, 0xa9, 9]);
        assert_eq!(reader.buffer(), Ok(&[7_u8, 8][..]));
        assert_eq!(reader.buffer(), Ok(&[0xc3_u8][..]));
        assert_eq!(reader.uint(), Ok(1193.0));
        assert_eq!(Reader::new(&[3, 1, 2]).buffer(), Err(Broken("Invalid typed array length")));
        assert_eq!(Reader::new(&[2, 0xc3, 0xa9]).string(), Ok("é"));
        assert_eq!(Reader::new(&[1, 0xff]).string(), Err(Broken("The encoded data was not valid.")));
        // A length that is not a number names no bytes, and nothing is read after it.
        let mut bytes = padded(147, 0);
        bytes.extend([1, 2, 3]);
        let mut reader = Reader::new(&bytes);
        assert_eq!(reader.buffer(), Ok(&[][..]));
        assert_eq!(reader.uint(), Err(Broken("Unexpected end of array")));
        assert_eq!(Reader::new(&padded(147, 1)).buffer(), Err(Broken("Invalid typed array length")));
    }

    #[test]
    fn writes_the_frames_of_y_protocols() {
        assert_eq!(sync_frame(STEP_1, &[0]), [0, 0, 1, 0]);
        assert_eq!(sync_frame(UPDATE, &[1, 2, 3]), [0, 2, 3, 1, 2, 3]);
        assert_eq!(awareness_frame(&[1, 5, 1, 4, b'n', b'u', b'l', b'l']), [1, 8, 1, 5, 1, 4, b'n', b'u', b'l', b'l']);
        let mut out = Vec::new();
        put_buffer(&mut out, &[9; 200]);
        assert_eq!(&out[..2], [0xc8, 0x01]);
    }
}
