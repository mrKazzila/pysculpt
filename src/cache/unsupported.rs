use std::{fs::File, io, path::Path};

pub(super) struct Directory;

impl Directory {
    pub(super) fn open(_path: &Path, _create: bool) -> io::Result<Self> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    pub(super) fn read(&self, _name: &str) -> io::Result<File> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    pub(super) fn write(&self, _name: &str, _header: &[u8], _payload: &[u8]) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    pub(super) fn clean(&self) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}
