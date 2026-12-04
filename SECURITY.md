# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| `0.2.x` | Yes |
| `< 0.2.0` | Upgrade to `0.2.x` |

## Built-in Security Practices

- **No Static Network / Telemetry Footprint**: Volti has zero telemetry and collects no analytics. When enabled, update checks only perform HTTPS `GET` requests to the public GitHub Releases API (`https://api.github.com/repos/EvanRar/Volti/releases/latest`) via dynamically loaded `winhttp.dll`.
- **Mandatory SHA-256 Verification Before Self-Update**: Downloaded `volti.exe` payloads must match the 64-character hex digest in `SHA256SUMS.txt` (verified via Windows `bcrypt.dll`) and pass basic PE validation before replacing the local executable.
- **Least Privilege**: Per-user installation into `%LOCALAPPDATA%\Programs\Volti` requires no Administrator (`UAC`) privileges (`requestedExecutionLevel level="asInvoker"`).

## Reporting a Vulnerability

If you discover a security issue (for example, in the updater, privilege handling, HID parser bounds, or installer), please report it privately via **GitHub Security Advisories** ("Report a vulnerability" in the Security tab) rather than opening a public issue.
