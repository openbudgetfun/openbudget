# Sign the Mac downloads

macOS refuses an app that a browser downloaded unless Apple has notarized it. These steps switch that
on for the files on each release: the OpenBudget app and the `openbudget` command. It is separate from
the [Mac App Store](mac-app-store.md), which uses other certificates.

Until step 5, releases carry the unsigned Mac files and no `.dmg`.

## 1. Make the certificate

Only the **Account Holder** of the Apple Developer team can make this kind of certificate.

1. On your Mac, open **Keychain Access**. Choose **Keychain Access → Certificate Assistant → Request a
   Certificate From a Certificate Authority**. Enter your email address, choose **Saved to disk** and
   leave the CA address empty.
2. On [developer.apple.com](https://developer.apple.com/account/resources/certificates/add), choose
   **Developer ID Application**, then **G2 Sub-CA**, and upload the request.
3. Download the certificate and open it, so that it joins its private key in your **login** keychain.
4. In Keychain Access, under **My Certificates**, select `Developer ID Application: <name> (<team>)`.
   Choose **File → Export Items**, the format **Personal Information Exchange (.p12)**, and a long new
   password.

Keep the `.p12` somewhere safe. Apple allows only a few of these certificates, and revoking one can
stop apps signed with it from being installed.

## 2. Make the notary key

1. In [App Store Connect](https://appstoreconnect.apple.com/access/integrations/api), open **Users and
   Access → Integrations → App Store Connect API → Team Keys**.
2. Add a key called `OpenBudget notary` with the **Developer** role. A key for one person does not
   work, because it has no issuer.
3. Download the `.p8` file, which Apple offers once. Note the **Key ID** and the **Issuer ID** above the
   list.

## 3. Store the five values

In the 1Password vault `openbudget`, make an item called `desktop-release` with these fields:

| Field                                  | Value                                                       |
| -------------------------------------- | ----------------------------------------------------------- |
| `LEPTOSKIT_MACOS_CERTIFICATE_P12`      | The `.p12` in base64: `base64 -i certificate.p12 \| pbcopy` |
| `LEPTOSKIT_MACOS_CERTIFICATE_PASSWORD` | The password from step 1                                    |
| `LEPTOSKIT_MACOS_NOTARY_KEY`           | The whole text of the `.p8` file, with its line breaks      |
| `LEPTOSKIT_MACOS_NOTARY_KEY_ID`        | The Key ID                                                  |
| `LEPTOSKIT_MACOS_NOTARY_ISSUER`        | The Issuer ID                                               |

[`monosecret.toml`](../../tools/desktop/monosecret.toml) reads exactly this item and nothing else.

## 4. Make the protected environment

1. In the repository's **Settings → Environments**, make `desktop-release`. Under **Deployment branches
   and tags**, choose **Selected branches and tags** and add only the branch `main`. Do this before the
   next step.
2. Make a 1Password service account that can only read the `openbudget` vault. Add its token to the
   environment as the secret `OP_SERVICE_ACCOUNT_TOKEN`. Do not add it to the repository or the
   organization.

A required reviewer is optional. With one, each release waits for an approval before the Mac files are
signed, and so before any file is attached.

## 5. Switch it on

```sh
gh variable set MAC_DOWNLOAD_SIGNING_ENABLED --body true --repo openbudgetfun/openbudget
gh workflow run signing-readiness.yml --ref main
```

The second command checks that the environment has a token. The next release is signed. Set the variable
to `false` to go back to unsigned files.

## What the release does

The [`downloads`](../../.github/workflows/downloads.yml) workflow runs
[`sign-macos.sh`](../../tools/desktop/sign-macos.sh) in a job of its own, on an Intel Mac. That job
downloads the files that were built, builds nothing, and never starts them. It:

1. reads the five values once and puts the certificate in a keychain that is deleted when the job ends;
2. signs the command inside the app, then the app, then the two command downloads, each with the
   hardened runtime and a secure timestamp;
3. makes the `.dmg`, sends it and the commands to Apple's notary service and waits for the answer;
4. staples Apple's ticket to the app and the `.dmg`, and checks both with `codesign`, `spctl` and
   `stapler`.

An Apple silicon Mac then opens both copies as if a browser had downloaded them, starts the app and runs the
command from both downloads. Only after that are the files of every platform attached.

A pull request that changes the packaging rehearses the signing on the Mac that built the app, with a
certificate made there, and then starts the signed app. It reads no secret and Apple is not asked.

The app has one entitlement, `com.apple.security.cs.allow-unsigned-executable-memory`. It runs its
screens as machine code, which the hardened runtime refuses without it.

A single program cannot carry Apple's ticket. The first time someone runs a command downloaded with a
browser, macOS asks Apple about it, which needs a connection.

## When it fails

No file is attached to the release, so nobody gets an unsigned Mac app by accident. The website and the
stores are not affected.

- **A secret could not be read:** do not retry. Check the item's name and fields, and the token.
- **Apple did not accept the file:** the job prints Apple's reasons.
- **Expected exactly one usable certificate:** the certificate has expired, or the `.p12` holds none or
  more than one.

Fix the cause, then rerun the failed jobs. To release without waiting, set
`MAC_DOWNLOAD_SIGNING_ENABLED` to `false` and run the workflow again on `main` with the release's tag.

The certificate lasts five years. An app that was signed and timestamped before it expires keeps
working.

Run `bash tests/test_sign_macos.sh` for the offline fixtures. Pull requests that change the packaging
also rehearse the signing on a Mac with a certificate made on the spot, without asking Apple.
