# Security policy

## Supported versions

Cellscope has no releases yet. Only the current `main` branch gets fixes.

## Reporting a vulnerability

Please do not open a public issue. Report it privately through GitHub:
[Report a vulnerability](https://github.com/kovarikl/cellscope/security/advisories/new).

Include the affected commit, how to reproduce the problem and what an attacker
could gain. This is a small project without guaranteed response times.

## What counts

Cellscope parses untrusted input: radio signals and recording files. Panics,
hangs, excessive memory use and wrong file access caused by such input are in
scope. So are leaks of private data through recordings, logs or output.

Weaknesses of GSM itself or of an operator's network are out of scope. Report
those to the operator or the GSMA.

## Sensitive data

Do not attach IQ recordings or decoded broadcast blocks, and do not list
channels together with the identity codes received on them: that reveals where a
recording was made. Say that you have such data, and we will agree on how to
share it.
