use std::path::PathBuf;

/// Errors produced by html-snap.
#[derive(Debug, thiserror::Error)]
pub enum Error {
	#[error("I/O error on {path}: {source}")]
	Io {
		path: PathBuf,
		#[source]
		source: std::io::Error,
	},

	#[error("browser error: {0}")]
	Browser(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

pub(crate) trait IoContext<T> {
	fn at(self, path: impl Into<PathBuf>) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
	fn at(self, path: impl Into<PathBuf>) -> Result<T> {
		self.map_err(|source| Error::Io {
			path: path.into(),
			source,
		})
	}
}
