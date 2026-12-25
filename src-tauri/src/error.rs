use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("Kiwi binary decode error: {0}")]
    Kiwi(String),

    #[error("Figma parse error: {0}")]
    FigmaParse(String),

    #[error("O arquivo é grande demais para abrir: o conteúdo passa do limite de {0} MB.")]
    FigTooLarge(u64),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("ACP protocol error: {0}")]
    Acp(String),

    #[error("Aguarde a instalação das dependências para enviar o pedido.")]
    InstallRunning,

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    #[error("A URL ultrapassa o limite de 8.192 bytes. Encurte o endereço e tente novamente.")]
    PreviewUrlTooLong,

    #[error("Comparação suspensa. A imagem continua instável no início da página. Não corrija o código com base nessas diferenças. Aguarde a estabilização e meça novamente.")]
    UnstableComparison,
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
