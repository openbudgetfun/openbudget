# Internal mobile updates

**Disabled.** Keep both switches unset and the shared `[codepush]` disabled.
There are no internal targets in the app today. This workflow only writes to a
private, mounted ReleaseStore. It never deploys a server or sends Wasm to a
public store. The four native review paths operate independently.

The public `ios` and `android` guests omit rollout admission and readiness
when the selected target inherits or repeats the exact inert shared policy.
This keeps them usable on 0.5.1 hosts without a rollout plugin. Build with
`--app-target` so the SDK passes `LEPTOSKIT_APP_TARGET` to Cargo. Without a
selector, the exemption requires an entirely disabled public fleet. Internal
or ambiguous builds require a live grant for protected actions. A disabled
host reply cannot grant permission.

## Ship the native host first

Bootstrap each platform with a reviewed native build that pairs the app with
the purchases plugin (methods 6 and 7) and the rollout SDK with single-use
recovery receipts. Pin immutable revisions and verify interruption and recovery
on devices before rollout. Device checks are still pending. Never enable this
guest on older hosts or try to add native capabilities through a guest update.
Archive the shipped build. Before enabling delivery, verify signing trust and
obtain fresh owner approval for the exact release and native track below.

## Owner setup before enabling either target

1. Review a compatible SDK revision, the internal distribution policy, audience
   and signing trust. Validate the exact plan, receipt, target and delivery
   schemas with that pinned CLI offline. In a separate reviewed native change,
   define only the dedicated `ios-internal` or `android-internal` target with its
   own platform. Set `distribution = "internal"` under
   `[targets.<target>.codepush.native_track]`. In `[targets.<target>.codepush]`
   require enabled updates, pinned verification keys, the approved private
   HTTPS server and logical channel, and the default
   `codepush` staging directory. Keep public targets disabled. Ship the native
   internal binary and archive its evidence before authorizing an update.
   Enforce opt-in membership and private access at the origin.
2. Provision protected main-only environments `<target>-prepare` and
   `<target>-sign` with owner review. Restrict each corresponding
   `openbudget-<target>-<phase>` Linux runner group to this protected workflow.
   Use different ephemeral hosts with fresh full checkouts, clean environments,
   no ambient credentials and a trusted, immutable PATH. Provision Git, gh,
   Bash 5, jq, Taplo, GNU coreutils, findutils and util-linux. Preinstall the
   exact reviewed lk and its offline evidence build dependencies. Never fetch
   tools or run candidate builds on signing hosts. Restrict network and
   filesystem access by role outside the workflow.
3. For each destination provision three separate durable, authenticated
   filesystems outside the checkout and runner temp. Use canonical absolute
   paths, private 0700 mount roots, and a regular `.openbudget-internal` file
   containing the unique 32 lowercase hex volume ID and a newline. No links.
   Mount approvals read-only everywhere. Give preparation write-once storage
   for new transfer slots and enforce immutability after sealing. Mount it
   read-only for signing. The origin must be absent on preparation hosts and
   writable only by the matching signer. Provision its private sibling
   directories `store/` and `claims/` and preserve them together across runs.
4. Install MonoSecret only on signing hosts. Provision the signing environment's
   `OP_SERVICE_ACCOUNT_TOKEN` with access only to the matching target item
   and `LEPTOSKIT_CODEPUSH_SIGNING_KEY` field. Never expose a provider token to
   preparation. The scoped profile passes just the signing key to delivery.
5. Set identical protected environment variables on both sides. Repository or
   organization defaults for these two names block the workflow.
   - `INTERNAL_LOCK` is a single JSON object with string fields `target`,
     `channel` (logical), `server`, `lk`, `lk_revision` (full Git SHA), `lk_sha256`,
     `monosecret`, `monosecret_sha256`, `approvals`, `approvals_id`,
     `transfer`, `transfer_id`, `origin`, `origin_id`. Executable and mount
     paths come exclusively from this lock. Use the same paths across roles.
   - `INTERNAL_APPROVAL_SHA256` pins the raw bytes of this release's
     `approval.json` as described below. Rotate it for every new release.
6. Enable only the reviewed repository switch, `INTERNAL_IOS_ENABLED` or
   `INTERNAL_ANDROID_ENABLED`, with the literal value `true`. Unset it to
   stop new jobs. Check in-flight jobs separately.

## Prepare the approval before merge

Create an immutable directory `<approvals>/<target>/<approval SHA-256>/`.
Store these files together, using lowercase SHA-256 of exact bytes.

- `request.json` uses the protected shipped-baseline schema. Set `app_id`
  to `com.openbudget.app`, the dedicated target, matching `ios` or `android`
  platform, `distribution` to `internal` and `intent` to `patch` or `minor`.
  Pin the release PR's exact Git tree as `candidate.commit = "tree:<40 hex>"`
  with its version and numeric build. Omit candidate evidence.
  Supply the actual shipped native commit, version, build and evidence.
  Include the previous guest and evidence if one has shipped. Neither a tag
  nor a pending upload proves shipment.
- `shipped/receipt.json` and, when applicable, `previous/receipt.json` each
  belong in their own complete SDK archive with native inputs, host, runtime,
  Wasm, data and codepush files. Pin these literal relative paths and receipt
  digests in the request. Include the approved candidate contract `data.json`
  beside the request. Preserve the original `shipped/codepush.json`. It must
  be enabled with the approved server, SDK app `openbudget_kit` and a derived
  `channel` of `native-v1-` followed by 64 lowercase hex digits. Its `track`
  must match the native package `com.openbudget.app`, shipped version and
  build, internal distribution and approved `logical_channel`. The SDK
  verifies the archive and native channel derivation.
- `approval.json` binds `app_id`, `target`, `platform`, logical `channel`, `tree`
  (bare Git tree), `version`, numeric `build`, `policy` equal to
  `internal-opt-in-only`, `request_sha256`, `data_sha256`, `lock_sha256`
  (exact variable bytes without an added newline), increasing positive integer
  `revision`, integer `expires_unix` within the next seven days and integer
  `basis_points` from 1 through 9999. Choose a small approved subset of the
  opt-in audience. The approval pins the tools, private channel and destination.

## Execution and recovery

Only a successful release workflow for the exact merged main commit, matching
published tag and version can enter the two protected jobs. The initial plan
must route to store solely for `missing_evidence` and omit `ota`. Preparation
builds evidence and requires an `ota` plan solely for `verified_guest_change`
with the same 64-digit lowercase hexadecimal release ID. Signing starts from
owner files, copies only the sealed candidate archive and independently
rechecks both plans. Each runner compares the echoed request and verifies
the OTA app, derived channel, exact paths and SHA-256 of `shipped/codepush.json`,
`candidate/runtime.json` and `candidate/app.wasm`. The seal binds the shipped
configuration digest, candidate files, final commit, tree, approval, complete
request digest and release ID. A store, reject or unknown final decision stops
the route before signing. Use the native review path where appropriate.

Delivery must report the same release ID, SDK app, derived native channel,
candidate version and build, plus a lowercase SHA-256 bundle hash. The
`rollout` object must match the approved revision, Unix expiry and basis
points, with `status` set to `running` and `requirement` set to `optional`.
An incomplete or inconsistent response blocks further delivery until reconciled.

Rerun the failed job for the same release while its approval is valid.
The transfer slot is unique per target and build. Revision claims serialize
delivery to that target's local journal. An interrupted delivery can retry only
the identical request, revision and policy. A matching completed claim skips
key access. Never reset a revision or erase a journal to force a retry.
A partial seal, changed identity, ambiguous result or expired approval requires
owner investigation. Freeze the destination, compare the private SDK journal,
claim and archive, and reconcile before authorizing further work. Preserve
evidence and do not blindly regenerate or re-sign. The SDK owns idempotency.
No automatic fallback, bootstrap or remote publication is available.

Run `bash tests/test_internal_codepush.sh` and `bash tests/test_release_gate.sh`
offline. They simulate storage, SDK, signing and GitHub responses. They do not
validate the production runner isolation, native client or a real SDK build.

## After an interruption on a phone

While offline, keep drafts open and preserve unsaved work before closing a
window or restarting. A lost reply can mean a change succeeded. Once connected,
sign in to the original account and check what was saved before acting again.

- Refresh the account register and check Entries for a saved draft, posting
  or reversal. Never resend an uncertain write to find out what happened.
- For recurring changes, use **Check schedules**. Undo may restore a deleted
  schedule but fail to pause it. Check its next date and whether it is active
  before making a correction.
- For each affected account, check store subscriptions. On the plan page,
  choose **Check plan status**. Use **Restore purchases** only to recover an
  existing purchase with the original store account. A missing claim or an
  unavailable reply cannot tell you whether you were charged. If unsure,
  contact support. Do not pay again or erase app data.

On an enabled host, open **Your budgets** and choose **Check update readiness**
above **Sign out**. Review saved entries, purchases, sign-ins and drafts in
every window, including work from before a restart. Confirm only when all work
is saved or reconciled. **Not now** discards just this review receipt. The
check never confirms recovery automatically or resends a write.

If work is still active, let it finish. If an interrupted operation remains
open, preserve your work before restarting and review it again afterwards.
Disabled or unsupported hosts hide the control. You can still inspect saved
work and restore purchases without confirming readiness.
