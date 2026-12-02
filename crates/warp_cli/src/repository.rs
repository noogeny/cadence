use serde::{Deserialize, Serialize};

/// Source-control provider for a repository checkout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RepositoryForge {
    #[serde(rename = "GITHUB")]
    GitHub,
    #[serde(rename = "GITLAB")]
    GitLab,
    #[serde(rename = "AZURE_DEVOPS")]
    AzureDevOps,
}
