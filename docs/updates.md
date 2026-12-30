# Updates

**Check for Updates** opens a local panel showing the running version,
operating system, architecture and stored update preference. To compare
versions, select **Open releases on GitHub**. Demo mode disables that button.
Opening the panel never polls a server or applies an update. This build has
no configured publisher feed. Enabling the preference alone cannot download
or install a new version.

## Offline update rehearsal

Use a new temporary profile to check a local release artifact before deciding how to install it. Silex never downloads, extracts, executes or installs a staged file. Rollback changes the staged selection only. It does not restore an installed application.

## Commands

1. Obtain the expected SHA-256 digest independently from a trusted release channel. Supply the 64 hexadecimal digits, without a filename. A digest computed from an untrusted download does not establish who published it.
2. Run `silex update init` and keep the returned temporary profile path private. Use that exact path for PROFILE below.
3. Run `silex update stage PROFILE FILE SHA256` for an existing local release file outside this profile. Stage another verified release in the same profile to retain the first as a backup.
4. Run `silex update status PROFILE` to verify the selected candidate and its backup again. A dash means that slot is empty.
5. Run `silex update rollback PROFILE` to verify the backup and make it the selected candidate again. Rollback consumes the backup slot and works even if the newer candidate is damaged.

Quote paths containing spaces. The commands return an error on mismatches, unsupported file types or lock contention.

## Signed profiles

Use a signed profile when a release publisher provides a detached OpenSSH signature. Obtain the publisher's Ed25519 public key through an independent trusted channel. Pass a single OpenSSH public key without options. No publisher key ships with the launcher.

```sh
silex update init-signed PUBLIC_KEY
silex update stage-signed PROFILE FILE SHA256 SIGNATURE
silex update status PROFILE
silex update recover PROFILE
silex update rollback PROFILE
```

The signature covers the original artifact bytes in namespace `silex-update-v1`. Silex constructs an allowed-signers policy for `silex-release` and pins its SHA-256 in the profile marker. The system [OpenSSH verifier](https://man.openbsd.org/ssh-keygen.1) checks the staged bytes before publication. Missing verifier support, a changed policy, a mismatched signature or an unsigned staging request fails the operation. Status verifies the stored signatures again. Rollback verifies the backup independently so damage to the current signature need not block the backup. The CLI never takes a private key.

## Interruption recovery

Run `silex update recover PROFILE` after an interrupted staging operation. Selection changes only when the synchronized state file is renamed. Recovery uses the last committed state and never promotes a scratch file. It rechecks the selected and backup artifacts, moves regular scratch files into a fresh archive under the disposable profile, and falls back to a verified backup if the selected artifact failed verification. A successful fallback consumes the backup slot. Recovery rejects symlinks at scratch paths, an invalid backup, an unreadable state record or a failed candidate without a usable backup. Inspect the disposable profile before retrying. Unreferenced immutable artifacts may remain.

## Design and limits

The profile gets a random name under the system temporary directory. A matching marker and exclusive file lock keep cooperating writers apart. On Unix the directory requests mode 0700 and new files request 0600. Windows inherits the temporary directory ACL. Use a trusted private temporary location. The marker and digest records do not authenticate the profile against another process running as the same user.

Staging accepts regular files of 1 byte through 512 MiB and rejects a final symlink or the running application's canonical path. An exclusive scratch file receives the copy. RustCrypto SHA-256 streams bytes from the open file with the same size bound on every OS. The initial system utility approach rejected valid fixtures on Windows CI when PowerShell read redirected input. Detached signatures do not enforce platform package signing, release version, key rotation or downgrade policies. Use a local filesystem supporting hard links, file locking and rename.

The verified file is published under its digest without replacing an existing object. A synchronized temporary manifest is renamed into place to select the candidate and record the previous digest. Earlier artifacts remain until the profile is removed. On Unix, directory metadata is synchronized around publication and state replacement. Windows uses file synchronization and rename. Remove only the disposable profile created in step 2 when finished. The system can also reclaim temporary storage, so keep independent backups of installed software.

Linux filesystem tests use two synthetic byte strings and their pinned digests. They exercise success, mismatch, modified files, rollback, lock contention, occupied scratch files, marker validation and symlink rejection. A Linux test creates an ephemeral key, signs two synthetic files and checks wrong namespaces, signature swaps, rollback and policy tampering. No signing material enters source control. Signed mode still needs macOS and Windows verification.

During a parallel test run a second status request reported a busy profile
after the preceding operation had returned. Relying on descriptor closure
can extend the lock lifetime when a subprocess inherits a descriptor before
exec. The guard now explicitly unlocks on drop. A Unix regression test holds
a duplicate descriptor open and checks immediate reacquisition.

## Signed release metadata

Use a profile from `init-signed` and the publisher's detached proofs for
both files. The manifest and release file must already exist locally.

```sh
silex update stage-release PROFILE CHANNEL TARGET MANIFEST MANIFEST_SIG FILE FILE_SIG
```

The metadata proof covers the original UTF-8 JSON bytes in namespace
`silex-release-manifest-v1`. The artifact proof uses `silex-update-v1`.
Both proofs must match the profile's pinned publisher. Silex snapshots
up to 1 MiB of metadata, verifies the snapshot and parses those same
bytes. It checks the Silex identity, channel and exact target. The
copied artifact must match the signed length and digest before selection.
See [release metadata](release-manifest.md) for the validation rules.

The first successful manifest stage binds the profile to the supplied
channel (`stable` or `dev`) and target. Silex commits the sequence and
binding in the same state file as the selected and backup digests.
A subsequent manifest must advance that sequence, even after recovery
or rollback. Existing two-field profiles start without a binding.
A direct `stage-signed` operation preserves the binding and sequence
but does not require metadata. Use `stage-release` when sequence
enforcement is required.

A hash of the random profile name supplies a stable rollout cohort
from 0 through 99. The offline command uses the same decision code as
the scheduler. A required release bypasses percentage rollout but must
still advance the sequence. No profile identifier leaves the machine.

## Scheduling decisions

The decision layer accepts an explicit clock and activity samples. The
first automatic check becomes due after ten seconds. A stable build
checks hourly and a development build every ten minutes. Failures retry
after 5, 10, 20, 40 and finally 60 minutes. Six minutes without a result
terminates a pending operation. Validated metadata survives HTTP 304
responses when the caller supplied an ETag. Manual mode stops before
staging. Unattended installation requires a verified candidate, a
hidden launcher, at least five minutes of idle time and no assertion
preventing display sleep.

Tests use virtual time and all 100 rollout cohorts. They distinguish
transient errors from verification failures and check that a refused
digest stays blocked until a new digest is offered. The Linux signature
test also checks modified metadata, mismatched channels and sizes,
replayed releases and failed artifact verification. Local builds do
not dispatch network checks or replace the running executable.

## Operator rehearsal across restarts

Collect an independently trusted publisher public key, a signed manifest and
its matching signed desktop archive. Keep them outside the profile. For a
Linux x64 release, use a private shell and the following local commands.
Each invocation starts a new process.

```sh
profile="$(silex update init-signed publisher.pub)"
silex update stage-release "$profile" stable linux-x64 release.json release.json.sig desktop.tar.gz desktop.tar.gz.sig
silex update status-json "$profile"
silex update prepare "$profile"
```

Review the printed JSON before using any files. The schema is
`silex.update.v1`. Confirm `policy` is `signed` and inspect `staged.sha256`,
`staged.size` and the channel, target, sequence, version and format under
`staged.release`. Confirm this target matches the intended machine.
`backup` has the same shape. Empty slots are null. A null `release`
means the slot has no authenticated release metadata. Direct stages and
older profiles remain readable but need a new signed release before
preparation. `high_water` records the highest accepted release sequence,
or null before the first release. Rollback and recovery restore the
backup's own metadata while preserving this replay boundary.

Each read checks both occupied slots and their saved proofs. A missing
or invalid referenced proof fails verification. Preparation rechecks the
copied bytes against the digest and signature and checks the archive
prefix. It accepts signed Linux tar.gz and Windows or macOS ZIP releases.
Only `prepare` returns a non-null `prepared` field. Resolve that relative
path under the private profile. Each invocation uses a fresh directory
and a fixed filename, either `silex.tar.gz` or `silex.zip`.

Archive prefix checks cannot validate the contents. Inspect members and
platform signatures in isolation before extracting or executing anything.
After independent review of the extracted package and installer, preview
an existing direct installation upgrade from the extracted directory with
`python3 -B install.py upgrade`. For a new installation use
`python3 -B install.py install`. Leave off `--apply` for this rehearsal.
No command here activates a release. Previously prepared copies remain
independent of later rollbacks. Discard the disposable profile and copies
when finished.
