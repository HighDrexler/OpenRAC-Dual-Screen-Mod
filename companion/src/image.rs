//! The game's disc as OpenRAC keeps it in `iso_data/<game>/`: the files its set-up wrote with a sector map
//! (sectors.tsv, since November 2026), or in an older set-up the image itself (disc.iso). Read as one image.
//!
//! The map's lines are `first sector, sectors, bytes, file` (tab separated); a run's sectors past `bytes` read as
//! zeros (OpenRAC's port/assets/disc/sector_map.h).

use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

const SECTOR: u64 = 2048;

struct Run { first: u64, len: u64, bytes: u64, file: PathBuf }

pub struct DiscImage {
    runs: Vec<Run>,
    size: u64,
    at: u64,
    /// The run read last and its file.
    open: Option<(usize, File)>,
}

fn bad(text: String) -> Error { Error::new(ErrorKind::InvalidData, text) }

impl DiscImage {
    /// The disc in the set-up's folder `folder`, or the image `folder` is.
    pub fn open(folder: impl AsRef<Path>) -> Result<DiscImage> {
        let folder = folder.as_ref();
        let map = folder.join("sectors.tsv");
        if map.is_file() { return Self::from_map(folder, &std::fs::read_to_string(map)?); }
        let file = if folder.is_file() { folder.to_path_buf() } else { folder.join("disc.iso") };
        let bytes = std::fs::metadata(&file)?.len();
        Ok(DiscImage { runs: vec![Run { first: 0, len: bytes, bytes, file }], size: bytes, at: 0, open: None })
    }

    fn from_map(folder: &Path, text: &str) -> Result<DiscImage> {
        let mut lines = text.lines();
        if !lines.next().unwrap_or("").starts_with("# openrac sector map 1:") { return Err(bad("sectors.tsv: not a map of version 1".into())); }
        let (mut runs, mut size) = (Vec::new(), 0u64);
        for line in lines.filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let mut f = line.splitn(4, '\t');
            let mut number = || f.next().and_then(|v| v.parse::<u64>().ok());
            let (first, sectors, bytes) = (number(), number(), number());
            let (Some(first), Some(sectors), Some(bytes), Some(file)) = (first, sectors, bytes, f.next()) else { return Err(bad(format!("sectors.tsv: {line}"))) };
            let file = Path::new(file);
            // In order, without gaps, and inside the folder.
            if first * SECTOR != size || sectors == 0 || bytes > sectors * SECTOR || !file.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
                return Err(bad(format!("sectors.tsv: {line}")));
            }
            runs.push(Run { first: size, len: sectors * SECTOR, bytes, file: folder.join(file) });
            size += sectors * SECTOR;
        }
        if runs.is_empty() { return Err(bad("sectors.tsv: empty".into())); }
        Ok(DiscImage { runs, size, at: 0, open: None })
    }

    /// `len` bytes from byte `at`.
    pub fn read_at(&mut self, at: u64, len: usize) -> Result<Vec<u8>> {
        if at.checked_add(len as u64).map_or(true, |end| end > self.size) { return Err(ErrorKind::UnexpectedEof.into()); }
        let mut out = vec![0u8; len];
        self.at = at;
        self.read_exact(&mut out)?;
        Ok(out)
    }

    /// Fills `buf` as far as the disc goes: the bytes read.
    pub fn fill(&mut self, buf: &mut [u8]) -> Result<usize> {
        let mut n = 0;
        while n < buf.len() { match self.read(&mut buf[n..])? { 0 => break, k => n += k } }
        Ok(n)
    }
}

impl Read for DiscImage {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if self.at >= self.size || buf.is_empty() { return Ok(0); }
        let i = self.runs.partition_point(|r| r.first <= self.at) - 1;
        let run = &self.runs[i];
        let inside = self.at - run.first;
        let n = if inside >= run.bytes {
            let n = (buf.len() as u64).min(run.len - inside) as usize;
            buf[..n].fill(0);
            n
        } else {
            if self.open.as_ref().map(|o| o.0) != Some(i) { self.open = Some((i, File::open(&run.file)?)); }
            let file = &mut self.open.as_mut().unwrap().1;
            file.seek(SeekFrom::Start(inside))?;
            let n = (buf.len() as u64).min(run.bytes - inside) as usize;
            let n = file.read(&mut buf[..n])?;
            if n == 0 { return Err(bad(format!("{}: shorter than its run", run.file.display()))); }
            n
        };
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for DiscImage {
    fn seek(&mut self, to: SeekFrom) -> Result<u64> {
        let at = match to {
            SeekFrom::Start(v) => Some(v),
            SeekFrom::End(v) => self.size.checked_add_signed(v),
            SeekFrom::Current(v) => self.at.checked_add_signed(v),
        };
        self.at = at.ok_or_else(|| Error::from(ErrorKind::InvalidInput))?;
        Ok(self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_sector_map_and_an_image_alike() {
        let root = std::env::temp_dir().join(format!("ds-image-{}", std::process::id()));
        let (map, iso) = (root.join("map"), root.join("iso"));
        std::fs::create_dir_all(map.join("lumps")).unwrap();
        std::fs::create_dir_all(&iso).unwrap();
        let whole: Vec<u8> = (0..5 * 2048u32).map(|i| if (2048 + 100..2 * 2048).contains(&i) { 0 } else { (i * 7 / 3) as u8 }).collect();
        std::fs::write(iso.join("disc.iso"), &whole).unwrap();
        std::fs::write(map.join("lumps/a.bin"), &whole[..2048]).unwrap();
        std::fs::write(map.join("B.CNF"), &whole[2048..2148]).unwrap();
        std::fs::write(map.join("lumps/c.bin"), &whole[4096..]).unwrap();
        std::fs::write(map.join("sectors.tsv"), "# openrac sector map 1: first sector, sectors, bytes, file\n0\t1\t2048\tlumps/a.bin\n1\t1\t100\tB.CNF\n2\t3\t6144\tlumps/c.bin\n").unwrap();
        for folder in [&map, &iso] {
            let mut d = DiscImage::open(folder).unwrap();
            assert_eq!(d.seek(SeekFrom::End(0)).unwrap(), whole.len() as u64);
            assert_eq!(d.read_at(0, whole.len()).unwrap(), whole);
            assert_eq!(d.read_at(2000, 3000).unwrap(), &whole[2000..5000]);
            assert!(d.read_at(whole.len() as u64 - 1, 2).is_err());
        }
        std::fs::write(map.join("sectors.tsv"), "# openrac sector map 1: x\n0\t1\t2048\t../a.bin\n").unwrap();
        assert!(DiscImage::open(&map).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
