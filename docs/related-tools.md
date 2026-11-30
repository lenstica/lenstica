# Related tools

Tools that cover part of what Lenstica does, or that a lens could build on.
"Used" means Lenstica already reads its data or output.

- [Secrets](#secrets)
- [Containers](#containers)
- [Package cooldown](#package-cooldown)
- [Vulnerabilities and malware](#vulnerabilities-and-malware)
- [Network](#network)
- [Firewalls](#firewalls)
- [System state](#system-state)
- [Code and application scanning](#code-and-application-scanning)
- [Registry-side protection](#registry-side-protection)
- [Questions](#questions)

## Secrets

| Tool | What it is | In Lenstica |
|------|------------|-------------|
| [TruffleHog](https://github.com/trufflesecurity/trufflehog) | Finds and verifies secrets in git history, files and cloud storage | Used: external lens format `trufflehog` |
| [gitleaks](https://github.com/gitleaks/gitleaks) | Secret scanner for git repositories and files | Used: external lens format `gitleaks` |
| [betterleaks](https://github.com/betterleaks/betterleaks) | Secret scanner | |
| [detect-secrets](https://github.com/Yelp/detect-secrets) | Secret detection with a baseline file, for pre-commit | |
| [Kingfisher](https://github.com/mongodb/kingfisher) | Secret scanner with live validation | |
| [Titus](https://github.com/praetorian-inc/titus) | Secret scanner | |
| [Trivy](https://github.com/aquasecurity/trivy) | Vulnerabilities, misconfigurations and secrets in images, file systems and repositories | |
| ggshield | GitGuardian's CLI | |
| ripsecrets | Fast secret scanner for pre-commit | |
| git-secrets | Git hooks that refuse commits containing secrets | |
| NHI Hound | Non-human identities | |

## Containers

| Tool | What it is | In Lenstica |
|------|------------|-------------|
| [SecretScanner](https://github.com/deepfence/SecretScanner) | Secrets in container images and file systems | Prior art for L-3 (container images) |

## Package cooldown

| Tool | What it is | In Lenstica |
|------|------------|-------------|
| [cooldowns.dev](https://cooldowns.dev/) | Explainer and reference for dependency cooldowns | |
| [romnn/cooldown](https://github.com/romnn/cooldown) | Cooldown tool | |
| [mprpic/cooldowns](https://github.com/mprpic/cooldowns) | Cooldown tool | |

Articles on the settings are under [Further reading](cooldown.md#further-reading) in the cooldown doc.

## Vulnerabilities and malware

| Tool | What it is | In Lenstica |
|------|------------|-------------|
| [OSV.dev](https://osv.dev/) | Open vulnerability database across ecosystems | Used: the `osv` lens |
| OSV-Scanner | OSV.dev's scanner for lockfiles and images | Used: external lens format `osv-scanner` |
| [Aikido Safe Chain](https://github.com/AikidoSec/safe-chain) | Blocks malicious packages at download time | Used: the `safe-chain` lens checks it is installed, and the `aikido` lens reads Aikido's malware lists |
| [CISA KEV catalog](https://www.cisa.gov/known-exploited-vulnerabilities-catalog) | Vulnerabilities known to be exploited in the wild | Not yet: [#53](https://github.com/olekslitus/lenstica/issues/53) |
| govulncheck | Go vulnerabilities, only in code that is actually called | |
| cargo audit | RustSec advisories for `Cargo.lock` | |
| Grype | Vulnerability scanner for images and file systems | |
| [rafter-cli](https://github.com/raftersecurity/rafter-cli) | | |
| [dragonguard](https://github.com/DragonSecurity/dragonguard) | | |

## Network

| Tool | What it is | In Lenstica |
|------|------------|-------------|
| [Zeek](https://github.com/zeek/zeek) | Network traffic analysis | Prior art for L-8 ([#42](https://github.com/olekslitus/lenstica/issues/42)) |
| [Suricata](https://github.com/oisf/suricata) | Network intrusion detection and prevention | Prior art for L-8 ([#42](https://github.com/olekslitus/lenstica/issues/42)) |
| [Sniffnet](https://github.com/GyulyVGC/sniffnet) | Desktop app that shows network traffic | Prior art for L-8 ([#42](https://github.com/olekslitus/lenstica/issues/42)) |
| [LibreNMS](https://github.com/librenms/librenms) | Network and infrastructure monitoring | |
| [Nagios Core](https://github.com/NagiosEnterprises/nagioscore) | Infrastructure monitoring | |
| [Zabbix](https://github.com/zabbix/zabbix) | Infrastructure monitoring | |

## Firewalls

| Tool | What it is | In Lenstica |
|------|------------|-------------|
| [LuLu](https://github.com/objective-see/lulu) | Outbound firewall for macOS | L-9 ([#43](https://github.com/olekslitus/lenstica/issues/43)) can check it is installed and running |
| [OpenSnitch](https://github.com/evilsocket/opensnitch) | Application firewall for Linux | L-9 ([#43](https://github.com/olekslitus/lenstica/issues/43)) |
| [simplewall](https://github.com/henrypp/simplewall) | Windows Filtering Platform firewall | L-9 ([#43](https://github.com/olekslitus/lenstica/issues/43)) |

## System state

| Tool | What it is | In Lenstica |
|------|------------|-------------|
| [osquery](https://github.com/osquery/osquery) | Operating system state as SQL tables | |
| Falco | Runtime security for containers and Kubernetes | |
| [Wazuh](https://github.com/wazuh/wazuh) | Open-source XDR and SIEM | |

## Code and application scanning

| Tool | What it is | In Lenstica |
|------|------------|-------------|
| [Opengrep](https://github.com/opengrep/opengrep) or [Semgrep](https://github.com/semgrep/semgrep) | Static analysis with pattern rules | |
| Checkov | Infrastructure-as-code misconfiguration scanner | |
| [Nuclei](https://github.com/projectdiscovery/nuclei) | Template-based vulnerability scanner | |
| [ZAP](https://www.zaproxy.org/) | Web application scanner (DAST) | |
| [Aikido DAST](https://www.aikido.dev/attack/surface-monitoring-dast) | Hosted attack-surface monitoring and DAST | |
| Warp | | |

## Registry-side protection

These block packages at an organisation's registry or proxy rather than on the developer's machine.

| Tool | What it is |
|------|------------|
| [Sonatype Repository Firewall](https://help.sonatype.com/en/repository-firewall.html) | Blocks risky packages at a Nexus proxy |
| [JFrog Curation](https://jfrog.com/curation/) | Blocks packages at an Artifactory proxy by policy |
| [Cloudsmith](https://cloudsmith.com/) | Hosted package registry with policies |

## Questions

- What is [SLSA](https://slsa.dev/), and should Lenstica check provenance (npm provenance, PyPI attestations) or publish its own ([#50](https://github.com/olekslitus/lenstica/issues/50))?
