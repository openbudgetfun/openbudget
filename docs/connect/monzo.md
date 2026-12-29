# Connect Monzo to OpenBudget

Once Monzo is connected, your transactions arrive in OpenBudget on their own. You make a private key at Monzo, and OpenBudget uses it to read your account. OpenBudget never uses it to move money.

**Connecting with your own key is free in OpenBudget and free at Monzo.**

> **Never paste your Monzo client secret into a chat, an email or a message, even to someone who is helping you.** Paste it only into OpenBudget's own form.

## Before you start

- Open the form: <https://openbudget.fun/banks/monzo>. It asks you to sign in to OpenBudget if you need to, then shows these same steps for your budget.
- It is easiest on a computer, with the Monzo app on your phone beside you.
- Monzo asks you to approve twice in its app: once for its developer site, and once for OpenBudget.

## 1. Sign in to Monzo for Developers

1. Open <https://developers.monzo.com>.
2. Choose “Sign in with your Monzo account”, then “Continue to login”.
3. Type the email address of your own Monzo account.
4. Monzo emails you a link. Open it.
5. Your Monzo app asks to allow access to your data. Choose “Approve”. Until you do, Monzo does not save the client you make in the next step.

**It worked when** you see “Clients” at the top of Monzo's page.

## 2. Make a client, which is your key

Choose “Clients”, then “New OAuth Client”, and fill it in like this:

| Box at Monzo    | What to put in it                                                                                 |
| --------------- | ------------------------------------------------------------------------------------------------- |
| Name            | `OpenBudget`                                                                                      |
| Logo URL        | Leave it empty                                                                                    |
| Redirect URLs   | The address OpenBudget's form shows, copied with its button: `https://openbudget.fun/banks/monzo` |
| Description     | `My own budget`                                                                                   |
| Confidentiality | `Confidential`                                                                                    |

Then choose “Submit”.

**It worked when** you see OpenBudget in the list of your clients. If it is not there, look in the Monzo app for a request to approve. Approve it, then make the client again.

## 3. Copy its ID and secret here

1. Choose OpenBudget in Monzo's list of clients.
2. Copy “Client ID” into the first box of OpenBudget's form.
3. Copy “Client Secret” into the second box. “Owner ID” is not needed.

OpenBudget keeps the secret sealed and never shows it again.

## 4. Open Monzo and sign in

1. In OpenBudget's form, choose “Open Monzo and approve”.
2. Monzo emails you one more link. Open it in the same browser, and it brings you back to OpenBudget.

## 5. Approve in the Monzo app

Your phone asks once more, this time for your new client. Choose “Approve” within 15 minutes, and confirm it is you.

**It worked when** OpenBudget counts your transactions as they arrive, and then says Monzo is connected.

Approve soon after you are asked: Monzo shares your older transactions only for five minutes after you approve, and OpenBudget starts fetching them straight away. After that it shares the last 90 days. If some are missed, OpenBudget says so, and connecting again fetches the rest.

## If something goes wrong

- **OpenBudget says Monzo can't be connected from your account.** Monzo's rules limit who may use its API, so OpenBudget opens this only for people it has allowed. You can import a file from Monzo instead.
- **OpenBudget says the sign-in could not be finished.** Start again from the form. If the secret was copied wrongly, choose “Use a different client” and enter both again.
- **Monzo does not accept the address.** The redirect address in your client has to be exactly the one OpenBudget shows, with nothing before or after it.
- **OpenBudget says “Reconnect Monzo”.** Monzo asks for your approval again from time to time. Choose it and approve. Everything already there stays, and it carries on where it left off.
- **You want to use a different client while Monzo is connected**, such as when the secret was shared by mistake. Open the account in OpenBudget and choose “Disconnect”. Then make a new client at Monzo and connect again with that one. Everything already brought in stays.

## If you are helping someone else

Give one step at a time and wait until they see what “It worked when” describes. Link them to the form above. Never ask for the client secret, the links in Monzo's emails or the address they come back to. If they paste a secret into the chat, do not repeat it. Tell them it has been shared, and to make a new client.
