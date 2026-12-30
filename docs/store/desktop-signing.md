# Sign the Mac and Windows downloads

Each release carries the OpenBudget app and the `openbudget` command. These steps get the
[Mac](#mac) and the [Windows](#windows) files signed. They are switched on apart from each other, and a
release goes out unsigned for a system that is off.

## Mac

macOS refuses an app that a browser downloaded unless Apple has notarized it. This is separate from the
[Mac App Store](mac-app-store.md), which uses other certificates.

Until step 5, releases carry the unsigned Mac files and no `.dmg`.

### 1. Make the certificate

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

### 2. Make the notary key

1. In [App Store Connect](https://appstoreconnect.apple.com/access/integrations/api), open **Users and
   Access → Integrations → App Store Connect API → Team Keys**.
2. Add a key called `OpenBudget notary` with the **Developer** role. A key for one person does not
   work, because it has no issuer.
3. Download the `.p8` file, which Apple offers once. Note the **Key ID** and the **Issuer ID** above the
   list.

### 3. Store the five values

In the 1Password vault `openbudget`, make an item called `desktop-release` with these fields:

| Field                                  | Value                                                       |
| -------------------------------------- | ----------------------------------------------------------- |
| `LEPTOSKIT_MACOS_CERTIFICATE_P12`      | The `.p12` in base64: `base64 -i certificate.p12 \| pbcopy` |
| `LEPTOSKIT_MACOS_CERTIFICATE_PASSWORD` | The password from step 1                                    |
| `LEPTOSKIT_MACOS_NOTARY_KEY`           | The whole text of the `.p8` file, with its line breaks      |
| `LEPTOSKIT_MACOS_NOTARY_KEY_ID`        | The Key ID                                                  |
| `LEPTOSKIT_MACOS_NOTARY_ISSUER`        | The Issuer ID                                               |

[`monosecret.toml`](../../tools/desktop/monosecret.toml) reads exactly this item and nothing else.

### 4. Make the protected environment

1. In the repository's **Settings → Environments**, make `desktop-release`. Under **Deployment branches
   and tags**, choose **Selected branches and tags** and add only the branch `main`. Do this before the
   next step.
2. Make a 1Password service account that can only read the `openbudget` vault. Add its token to the
   environment as the secret `OP_SERVICE_ACCOUNT_TOKEN`. Do not add it to the repository or the
   organization.

A required reviewer is optional. With one, each release waits for an approval before the Mac files are
signed, and so before any file is attached.

### 5. Switch it on

```sh
gh variable set MAC_DOWNLOAD_SIGNING_ENABLED --body true --repo openbudgetfun/openbudget
gh workflow run signing-readiness.yml --ref main
```

The second command checks that the environment has a token. The next release is signed. Set the variable
to `false` to go back to unsigned files.

### What the release does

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

### When it fails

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

## Windows

Windows warns about a program from an unknown publisher. [Microsoft Artifact Signing](https://learn.microsoft.com/en-us/azure/artifact-signing/overview) signs ours in the name of the
company, KickJump. Microsoft keeps the certificate, so there is no file or password to look after.

Until step 9, releases carry the unsigned Windows files.

**What it costs:** the Basic plan is **$9.99 a month** for 5,000 signatures. A release uses 6. See
[Microsoft's comparison of the plans](https://learn.microsoft.com/en-us/azure/artifact-signing/how-to-change-sku)
and its [price page](https://azure.microsoft.com/en-us/pricing/details/artifact-signing/), which shows
your currency. **Paying starts when the account exists (step 3), not when Microsoft has checked the
company.** That check takes 1 to 30 business days, or longer if they ask for documents.

**Who does what:** only Ifiok can do the steps marked **Ifiok only**. They need a payment card, a
passport or other photo ID, a phone, or an owner's sign-in. Anyone who is an administrator of this
repository can do the others. Steps 1 to 5 take about an hour. Then wait for Microsoft before step 6.

### 1. Get a paid Azure subscription (Ifiok only)

Azure is Microsoft's cloud. A subscription is what it sends the bill to.

1. Sign in to the [Azure portal](https://portal.azure.com) with the Microsoft account that will own this.
   If it has no Azure yet, [sign up](https://azure.microsoft.com/en-us/pricing/purchase-options/azure-account)
   and choose **Pay as you go**.
2. Search for **Subscriptions** at the top and open yours. If it says free or trial, choose **Upgrade
   subscription**, add a card and choose the **Basic** support plan, which is free. Microsoft refuses to
   sign with a free, trial or sponsored subscription.
3. Keep the **Subscription ID** for step 7.

### 2. Allow the signing service (Ifiok only)

1. In the subscription, open **Settings → Resource providers**.
2. Find **Microsoft.CodeSigning**. Select its **…** menu, then **Register**.
3. Wait until it says **Registered**. That can take a few minutes.

### 3. Make the signing account (Ifiok only)

Paying starts here.

1. Search for **Artifact Signing Accounts** and choose **Create**.
2. **Resource group:** choose **Create new** and call it `openbudget-signing`.
3. **Account name:** for example `openbudget`. It must be unused by anyone in the world, 3 to 24 letters
   and numbers.
4. **Region:** **West Europe**. Its address, for step 7, is `https://weu.codesigning.azure.net`. For
   **North Europe** it is `https://neu.codesigning.azure.net`. The region cannot be changed later.
5. **Pricing:** **Basic**. Then **Review + Create**, **Create**, and **Go to resource**.

### 4. Let yourself ask for the check (Ifiok only)

Even the owner needs this role, or the button in step 5 stays grey.

1. In the signing account, open **Access control (IAM)**. Choose **Add → Add role assignment**.
2. Select **Artifact Signing Identity Verifier**, then **Next**.
3. Keep **User, group, or service principal**, choose **Select members**, pick yourself, then **Review +
   assign**.

### 5. Have Microsoft check the company (Ifiok only)

1. Open the company's page on [Companies House](https://find-and-update.company-information.service.gov.uk/)
   and keep it beside you. Copy the name, number and registered office from there, letter for letter. A
   wrong letter means starting again. If the page is out of date, correct it there first.
2. In the signing account, open **Objects → Identity validations**. Select **Organization**, then **New
   identity → Public**.
3. Fill in the form:

   | Field                         | What to enter                                                                                |
   | ----------------------------- | -------------------------------------------------------------------------------------------- |
   | **Organization Name**         | The registered name, exactly as on Companies House, including "Limited" or "Ltd"             |
   | **Website url**               | The company's own website                                                                    |
   | **Primary Email**             | Your own mailbox at the company's domain. Not a shared one or a list. It must accept links   |
   | **Secondary Email**           | Another address at the same domain                                                           |
   | **Business Identifier**       | The company number                                                                           |
   | **Seller ID**                 | The Microsoft Store seller ID from Partner Center, if there is one. Otherwise leave it empty |
   | **Street**, **City** and more | The registered office                                                                        |
   | **First Name**, **Last Name** | Yours, exactly as in your passport or other photo ID                                         |

4. Look at **Certificate subject preview**: people will see that name in Windows. Then choose **Create**.
5. Open the email from Microsoft and follow its link **within seven days**. After that the request fails
   and you start again. Look in the spam folder too.
6. When the request says **Action Required**, select it and follow its link to prove who you are. You need
   your photo ID and a phone with the **Microsoft Authenticator** app.
7. Wait for **Completed**. If Microsoft emails to ask for documents, upload them in the portal. There are
   three attempts, and each document must be less than a year old.

A second request does not speed up the first. If the check fails for good, delete the signing account so
that the payments stop.

### 6. Make the certificate profile (Ifiok only)

1. In the signing account, open **Objects → Certificate profiles**. Choose **Create → Public Trust**. Not
   **Public Trust Test**, which Windows does not trust.
2. **Certificate Profile Name:** for example `openbudget-downloads`.
3. **Verified CN and O:** the company from step 5. Leave the street address and postal code out.
4. In **Certificate Subject Preview**, copy the text after `CN=`, up to the comma before `O=`. That is
   `WINDOWS_SIGNER_NAME` in step 7. Then choose **Create**.

### 7. Let GitHub sign, without a password

First make the protected environment, in the repository's **Settings → Environments**:

1. Choose **New environment** and call it `windows-release`.
2. Under **Deployment branches and tags**, choose **Selected branches and tags** and add only the branch
   `main`. Because of this, a pull request can never sign.

Then make an identity in Azure that trusts only that environment (**Ifiok only**):

1. In the Azure portal, search for **Managed Identities** and choose **Add** or **Create**. Use the resource group
   `openbudget-signing`, the region of step 3 and the name `openbudget-github`.
2. Open it. Keep the **Client ID** and **Subscription ID** from its overview.
3. Open **Settings → Federated credentials → Add Credential**. Choose **GitHub Actions deploying Azure
   resources**, and enter:

   | Field            | Value             |
   | ---------------- | ----------------- |
   | **Organization** | `openbudgetfun`   |
   | **Repository**   | `openbudget`      |
   | **Entity**       | **Environment**   |
   | **Environment**  | `windows-release` |
   | **Name**         | `windows-release` |

   The **Subject identifier** must then read `repo:openbudgetfun/openbudget:environment:windows-release`.
   A mistake here shows only in step 8.
4. Go back to the signing account and open **Access control (IAM) → Add → Add role assignment**. Select
   **Artifact Signing Certificate Profile Signer**, then **Next**. Choose **Managed identity → Select
   members**, pick `openbudget-github`, then **Review + assign**. It can take a few minutes to count.
5. Search for **Microsoft Entra ID**. Keep the **Tenant ID** from its overview.

Last, open the `windows-release` environment on GitHub and add these. None of them is a password, but
GitHub hides the three secrets in its public logs.

| Kind     | Name                       | Value                                        |
| -------- | -------------------------- | -------------------------------------------- |
| Secret   | `AZURE_CLIENT_ID`          | The identity's **Client ID**                 |
| Secret   | `AZURE_TENANT_ID`          | The **Tenant ID**                            |
| Secret   | `AZURE_SUBSCRIPTION_ID`    | The **Subscription ID**                      |
| Variable | `WINDOWS_SIGNING_ENDPOINT` | The address from step 3                      |
| Variable | `WINDOWS_SIGNING_ACCOUNT`  | The account name from step 3                 |
| Variable | `WINDOWS_SIGNING_PROFILE`  | The profile name from step 6                 |
| Variable | `WINDOWS_SIGNER_NAME`      | The name from step 6, with the same capitals |

### 8. Try it

```sh
gh workflow run windows-signing-check.yml --ref main --repo openbudgetfun/openbudget
```

[This run](../../.github/workflows/windows-signing-check.yml) signs one small file with the real
certificate and checks it as a release does. It publishes nothing. Go on only when it is green.

### 9. Switch it on

```sh
gh variable set WINDOWS_DOWNLOAD_SIGNING_ENABLED --body true --repo openbudgetfun/openbudget
```

The next release is signed. Set the variable to `false` to go back to unsigned files. A release that
already has its files keeps them: they are never replaced.

### What the release does with the Windows files

The [`downloads`](../../.github/workflows/downloads.yml) workflow runs
[`sign-windows.sh`](../../tools/desktop/sign-windows.sh) in a job of its own. That job downloads the files
that were built, builds no program and starts none. It:

1. unpacks the app and both commands, and takes the uninstaller out of Inno Setup;
2. signs in to Azure as this one job and signs those five programs;
3. checks them, packs the app's `.zip` and makes the installer from them, then signs the installer;
4. unpacks every download again, checks each program in it, and writes the checksums last.

A check passes only when `signtool verify /pa` does, the name is `WINDOWS_SIGNER_NAME` and there is a
timestamp. The certificates last about three days. The timestamp keeps a file trusted after that.

A second Windows computer then installs the app, starts it and removes it. It checks the signature of
each installed program, including the uninstaller. Only after that are the files of every system attached.

A pull request that changes the packaging takes the same steps with a certificate made on the spot, which
nobody else trusts. It cannot sign in to Azure.

### What people still see

A signature shows who made the program. It does not switch off SmartScreen at once: Windows may still say
it protected your PC until enough people have downloaded the files. That gets better by itself.

### When signing for Windows fails

No file is attached to the release, so nobody gets an unsigned Windows app by accident. The website and
the stores are not affected.

- **A value is missing:** the job names it. Compare it with the table in step 7.
- **`azure/login` fails:** compare the three IDs, and the **Subject identifier** in step 7.
- **Signing ends with 403:** the role in step 7, the account name or the profile name is wrong, or the
  address is of another region.
- **Signed by another name:** `WINDOWS_SIGNER_NAME` differs from the certificate. Compare every letter.

Fix the cause, run step 8, then rerun the failed jobs. To release without waiting, set the variable to
`false` and run the workflow again on `main` with the release's tag.

Microsoft's check of the company expires. It sends emails from 60 days before. When it has expired,
signing stops until Ifiok has it renewed in **Identity validations**. Files that are already signed stay
trusted.
