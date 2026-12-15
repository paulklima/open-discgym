# Security policy

## Supported versions

Only the latest release and the `develop` branch receive fixes.

## Reporting a vulnerability

Please **do not open a public issue**. Report vulnerabilities privately through GitHub: *Security → Report a vulnerability* in this repository ([private vulnerability reporting](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability)).

Include what is affected, how to reproduce it and the impact you expect. You will get an answer as soon as possible; this is a volunteer project, so please allow some days.

## Scope notes

- The application runs locally and sends no data anywhere. Anything that would transmit data without an explicit user action is treated as a security bug.
- `tools/sensor/` runs on the host with the user's rights and only reads from the board. Anything that writes to the device or escalates privileges is a security bug.
