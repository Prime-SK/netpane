# Security Policy

Because Netpane runs a privileged background service (`netpane-daemon`) and manages firewall rules via the Windows Filtering Platform (WFP), we treat security bugs with top priority.

## Supported Versions

| Version | Supported |
| :--- | :--- |
| `0.1.x` (development) | Yes |

## Reporting a Vulnerability

**Please do not open a public GitHub issue for security vulnerabilities.**

Instead, report security issues privately using **GitHub Private Vulnerability Reporting** under the repository's **Security** tab (Security Advisories).

Please include:
- A clear description of the vulnerability and potential impact (e.g., local privilege escalation over Named Pipe IPC, firewall bypass, daemon crash / DoS, or memory safety bug).
- Step-by-step reproduction instructions or a minimal proof of concept.
- Your Windows version and Netpane build version.

We aim to acknowledge reports within **72 hours** and share a fix timeline as soon as we confirm the issue.

## Security Architecture Guarantees

- **Least-Privilege Split:** Only `netpane-daemon` runs elevated. The desktop UI runs as a normal unprivileged user.
- **IPC Isolation:** Daemon-to-UI communication uses a local Windows Named Pipe with strict OS ACLs — never an unauthenticated TCP port.
- **Zero Browser / WebView Surface:** The desktop UI is 100% pure Rust (GPUI + DirectX 11) with no embedded browser engine, HTML rendering, or JavaScript runtime.
- **Zero Telemetry:** Netpane never transmits network logs, installed app lists, or visited hostnames off your device.
