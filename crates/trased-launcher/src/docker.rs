//! The real backend: browser containers through the Docker API, and their daemons over HTTP.
//!
//! Every container is made from the same fixed settings below. A caller of the launcher chooses
//! nothing about it: not the image, the user, the network, the limits or the security options.

use std::collections::HashMap;
use std::time::Duration;

use bollard::models::{ContainerCreateBody, HostConfig, RestartPolicy, RestartPolicyNameEnum};
use bollard::query_parameters::{CreateContainerOptionsBuilder, InspectContainerOptions, ListContainersOptionsBuilder, ListImagesOptionsBuilder, RemoveContainerOptionsBuilder, StartContainerOptions};
use serde_json::Value;

use crate::pool::{Backend, Found, Health, Leased};

/// Chrome's seccomp profile, the same file the fixed browser containers run with.
pub const SECCOMP: &str = include_str!("../../../docker/trased-browser/chrome-seccomp.json");

/// Marks every container this launcher made.
pub const LABEL: &str = "trased.launcher";
/// Which pool a container belongs to, so two launchers on one host leave each other's alone.
pub const POOL_LABEL: &str = "trased.launcher.pool";
/// The launcher's id for the container.
pub const ID_LABEL: &str = "trased.lease";

/// How the API reaches a container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    /// By container name, through Docker's DNS on the shared network. Production.
    Name,
    /// By the container's address on the network, for a caller that is not on it (the test suite).
    Ip,
}

#[derive(Clone, Debug)]
pub struct Spec {
    pub pool: String,
    /// An image reference, or a repository name alone for the newest image of that repository.
    pub image: String,
    pub network: String,
    pub address: Address,
    pub memory_mb: i64,
    pub cpus: f64,
    pub shm_mb: i64,
    pub pids_limit: i64,
    pub orphan_seconds: u64,
    pub egress_allow: Option<String>,
    pub seccomp: String,
}

pub struct Docker {
    docker: bollard::Docker,
    spec: Spec,
    http: reqwest::Client,
}

impl Docker {
    pub fn new(docker: bollard::Docker, spec: Spec) -> anyhow::Result<Docker> {
        let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(30)).build()?;
        Ok(Docker { docker, spec, http })
    }

    fn name(&self, id: &str) -> String {
        format!("trased-browser-{}-{id}", self.spec.pool)
    }

    /// The image new containers start from: the reference as given, or the newest image of a repository.
    async fn resolve_image(&self) -> anyhow::Result<String> {
        let image = &self.spec.image;
        if image.contains(':') || image.contains('@') {
            let found = self.docker.inspect_image(image, None::<bollard::query_parameters::InspectImageOptions>).await?;
            return found.id.ok_or_else(|| anyhow::anyhow!("image {image} has no id"));
        }
        let filters = HashMap::from([("reference", vec![format!("{image}:*")])]);
        let images = self.docker.list_images(Some(ListImagesOptionsBuilder::default().filters(&filters).build())).await?;
        images.into_iter().max_by_key(|i| i.created).map(|i| i.id).ok_or_else(|| anyhow::anyhow!("no image of {image} on this host"))
    }

    /// The fixed settings of every browser container.
    fn body(&self, image: String, id: &str, token: &str) -> ContainerCreateBody {
        let s = &self.spec;
        let mut env = vec![format!("BROWSERD_TOKEN={token}"), "BROWSER_MODE=headless".to_string(), format!("BROWSERD_ORPHAN_SECONDS={}", s.orphan_seconds)];
        if let Some(allow) = &s.egress_allow {
            env.push(format!("BROWSERD_EGRESS_ALLOW={allow}"));
        }
        let labels = HashMap::from([(LABEL.to_string(), "1".to_string()), (POOL_LABEL.to_string(), s.pool.clone()), (ID_LABEL.to_string(), id.to_string())]);
        let memory = s.memory_mb * 1024 * 1024;
        ContainerCreateBody {
            image: Some(image),
            user: Some("1001:1001".into()),
            env: Some(env),
            labels: Some(labels),
            host_config: Some(HostConfig {
                network_mode: Some(s.network.clone()),
                // Chrome's own sandbox needs this profile; it is never started with --no-sandbox.
                security_opt: Some(vec![format!("seccomp={}", s.seccomp), "no-new-privileges:true".into()]),
                cap_drop: Some(vec!["ALL".into()]),
                readonly_rootfs: Some(true),
                // Chrome's profile and browserd's scratch space: gone with the container.
                tmpfs: Some(HashMap::from([("/tmp".to_string(), String::new())])),
                shm_size: Some(s.shm_mb * 1024 * 1024),
                memory: Some(memory),
                memory_swap: Some(memory),
                nano_cpus: Some((s.cpus * 1e9) as i64),
                pids_limit: Some(s.pids_limit),
                // Nothing is published: the API reaches it on the internal network only.
                publish_all_ports: Some(false),
                port_bindings: None,
                restart_policy: Some(RestartPolicy { name: Some(RestartPolicyNameEnum::NO), maximum_retry_count: None }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// What Docker knows about one of the pool's containers.
    async fn found(&self, container: &str, created: Option<i64>) -> anyhow::Result<Found> {
        let c = self.docker.inspect_container(container, None::<InspectContainerOptions>).await?;
        let config = c.config.clone().unwrap_or_default();
        let labels = config.labels.clone().unwrap_or_default();
        let id = labels.get(ID_LABEL).cloned().unwrap_or_default();
        let token = config.env.unwrap_or_default().into_iter().find_map(|e| e.strip_prefix("BROWSERD_TOKEN=").map(str::to_string)).filter(|t| !t.is_empty());
        let host = match self.spec.address {
            Address::Name => self.name(&id),
            Address::Ip => c
                .network_settings
                .as_ref()
                .and_then(|n| n.networks.as_ref())
                .and_then(|n| n.get(&self.spec.network))
                .and_then(|n| n.ip_address.clone())
                .filter(|ip| !ip.is_empty())
                .ok_or_else(|| anyhow::anyhow!("container {container} has no address on {}", self.spec.network))?,
        };
        let running = c.state.as_ref().and_then(|s| s.running).unwrap_or(false);
        let age = age_of(created);
        Ok(Found { id, url: format!("http://{host}:7400"), token, running, age, image: c.image })
    }
}

/// How long ago a Unix time was. A container with no creation time is taken as old.
fn age_of(created: Option<i64>) -> Duration {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    created.map(|c| Duration::from_secs((now - c).max(0) as u64)).unwrap_or(Duration::from_secs(86_400))
}

impl Backend for Docker {
    async fn create(&self, id: &str, token: &str) -> anyhow::Result<Found> {
        let image = self.resolve_image().await?;
        let name = self.name(id);
        let options = CreateContainerOptionsBuilder::default().name(&name).build();
        self.docker.create_container(Some(options), self.body(image, id, token)).await?;
        if let Err(e) = self.docker.start_container(&name, None::<StartContainerOptions>).await {
            let _ = self.remove(id).await;
            return Err(e.into());
        }
        self.found(&name, Some(0)).await.map(|f| Found { age: Duration::ZERO, ..f })
    }

    async fn list(&self) -> anyhow::Result<Vec<Found>> {
        let filters = HashMap::from([("label", vec![format!("{LABEL}=1"), format!("{POOL_LABEL}={}", self.spec.pool)])]);
        let listed = self.docker.list_containers(Some(ListContainersOptionsBuilder::default().all(true).filters(&filters).build())).await?;
        let mut found = Vec::new();
        for c in listed {
            let Some(container) = c.id else { continue };
            match self.found(&container, c.created).await {
                Ok(f) => found.push(f),
                // Gone between the list and the look, or with no address: it goes. By name, the only
                // way the socket proxy lets the launcher remove a container.
                Err(_) => {
                    if let Some(name) = c.names.unwrap_or_default().first() {
                        let _ = self.docker.remove_container(name.trim_start_matches('/'), Some(RemoveContainerOptionsBuilder::default().force(true).build())).await;
                    }
                }
            }
        }
        Ok(found)
    }

    async fn remove(&self, id: &str) -> anyhow::Result<()> {
        match self.docker.remove_container(&self.name(id), Some(RemoveContainerOptionsBuilder::default().force(true).build())).await {
            Ok(()) => Ok(()),
            Err(bollard::errors::Error::DockerResponseServerError { status_code: 404, .. }) => Ok(()),
            // Already being removed.
            Err(bollard::errors::Error::DockerResponseServerError { status_code: 409, .. }) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    async fn health(&self, url: &str) -> Option<Health> {
        let res = self.http.get(format!("{url}/health")).timeout(Duration::from_secs(2)).send().await.ok()?;
        if !res.status().is_success() {
            return None;
        }
        let v: Value = res.json().await.ok()?;
        if v.get("error").is_some() {
            return None;
        }
        Some(Health { leased: v["leased"].as_bool().unwrap_or(false) })
    }

    async fn lease(&self, url: &str, token: &str) -> Leased {
        let sent = self.http.post(format!("{url}/lease?only_if_free=1")).bearer_auth(token).send().await;
        let res = match sent {
            Ok(res) => res,
            Err(e) => return Leased::Failed(e.into()),
        };
        match res.status().as_u16() {
            200..=299 => {
                let v: Value = res.json().await.unwrap_or(Value::Null);
                Leased::Ok { cdp_path: v["cdp_path"].as_str().unwrap_or("/cdp").to_string() }
            }
            409 => Leased::Taken,
            status => Leased::Failed(anyhow::anyhow!("the browser would not start ({status})")),
        }
    }

    async fn image(&self) -> Option<String> {
        self.resolve_image().await.ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Spec {
        Spec {
            pool: "main".into(),
            image: "trased-browser:x".into(),
            network: "browsers".into(),
            address: Address::Name,
            memory_mb: 1024,
            cpus: 1.5,
            shm_mb: 512,
            pids_limit: 1024,
            orphan_seconds: 900,
            egress_allow: None,
            seccomp: SECCOMP.into(),
        }
    }

    #[test]
    fn every_container_is_locked_down_the_same_way() {
        let d = Docker::new(bollard::Docker::connect_with_http("http://127.0.0.1:1", 1, bollard::API_DEFAULT_VERSION).unwrap(), spec()).unwrap();
        let body = d.body("sha256:abc".into(), "0123456789ab", "tok");
        assert_eq!(body.user.as_deref(), Some("1001:1001"));
        let host = body.host_config.unwrap();
        assert_eq!(host.cap_drop, Some(vec!["ALL".to_string()]));
        assert_eq!(host.readonly_rootfs, Some(true));
        assert!(host.port_bindings.is_none() && host.publish_all_ports == Some(false), "nothing is published");
        let opts = host.security_opt.unwrap();
        assert!(opts.iter().any(|o| o.starts_with("seccomp={")), "the seccomp profile is inlined");
        assert!(opts.iter().any(|o| o == "no-new-privileges:true"));
        assert!(host.privileged.is_none() && host.cap_add.is_none() && host.binds.is_none() && host.mounts.is_none());
        assert_eq!(host.network_mode.as_deref(), Some("browsers"));
        assert_eq!(host.memory, host.memory_swap, "no swap beyond the memory limit");
        assert_eq!(host.nano_cpus, Some(1_500_000_000));
        assert!(body.labels.unwrap().get(ID_LABEL).is_some_and(|v| v == "0123456789ab"));
        assert!(body.env.unwrap().contains(&"BROWSERD_TOKEN=tok".to_string()));
    }

    #[test]
    fn the_seccomp_profile_is_the_browsers_own() {
        let v: Value = serde_json::from_str(SECCOMP).unwrap();
        assert!(v.get("syscalls").is_some());
    }

}
