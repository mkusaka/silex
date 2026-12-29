# Offline update rehearsal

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
