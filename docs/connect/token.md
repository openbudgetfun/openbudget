# Connect a bank to OpenBudget with a setup token

Some banks have no direct connection to OpenBudget. For those, a separate company can read your bank and pass your transactions on. You connect your bank there, it gives you a setup token, and you paste that token into OpenBudget once. After that your transactions arrive on their own, several times a day. The connection can read your accounts. It cannot move money.

**OpenBudget charges nothing for this. You sign up with that company and pay it yourself.**

> **Never paste a setup token into a chat, an email or a message, even to someone who is helping you.** Whoever has it can read your bank accounts. Paste it only into OpenBudget's own form.

## Before you start

- Open the form: <https://openbudget.fun/banks/token>. It asks you to sign in to OpenBudget if you need to, then shows these same steps for your budget.
- Check which company reaches your bank. The form lists the ones your OpenBudget accepts.

| Company          | Where its banks are                             | What it charges                                     |
| ---------------- | ----------------------------------------------- | --------------------------------------------------- |
| SimpleFIN Bridge | US and Canada                                   | <https://beta-bridge.simplefin.org/>                |
| Lunch Flow       | UK, Europe, North America and some other places | <https://lunchflow.app/docs/guides/account/pricing> |

If neither reaches your bank, you can still import a file from it.

## 1. Connect your bank at the company

**SimpleFIN Bridge:** open <https://bridge.simplefin.org/simplefin/create>. Choose “Get started” and sign in with your email address. Then connect your bank there.

**Lunch Flow:** open <https://lunchflow.app/>. Choose “Start free trial” and sign up. Then connect your bank there.

**It worked when** the company's own page lists your bank.

## 2. Make a setup token there

**SimpleFIN Bridge:** under “Apps”, choose “New Connection” and name it OpenBudget. Then choose “Create Setup Token” and copy all of it.

**Lunch Flow:** choose “Destinations”, “Add Destination”, then “SimpleFIN Bridge”. Turn on the accounts to share, choose “Generate Setup Token” and copy all of it. It has to be used within 7 days.

**It worked when** you see one long line of letters and numbers.

## 3. Paste it here

In OpenBudget's form, paste the token into “Setup token” and choose “Connect”. The box is emptied as soon as you do. A token works only once, so there is no need to keep it.

**It worked when** the form shows the company's name and starts counting your transactions.

## 4. Say what each account is

Once everything has arrived, OpenBudget asks where each bank account goes, one at a time:

- **Link to an account you already have.** OpenBudget asks you to confirm first. What you already typed there is matched, so nothing appears twice.
- **Make a new account.** The company does not say what type of account it is, so OpenBudget asks you.
- **Do not use it.** Nothing from it is added.

## What you may see later

- **Transactions so far, and the rest tomorrow.** Each company can be asked only so many times a day. OpenBudget goes on by itself the next day.
- **Your subscription is not paid.** Nothing new arrives until you renew it with the company. Then updates go on by themselves.
- **OpenBudget is no longer let in.** Make a new setup token with the company, then choose “Paste a new token” in the form. Everything already there stays, and it carries on where it left off.
- **Sign in to one bank again.** Do that on the company's site. Your other banks go on meanwhile.

## If something goes wrong

- **The token was not accepted.** Check that you copied all of it. If it was used before, or is an old one, make a new one with the company.
- **OpenBudget says bank tokens cannot be used here.** Whoever runs your OpenBudget has not turned them on. You can import a file from your bank instead.

## To stop it

Open the form again, or the account in OpenBudget, and choose “Disconnect”. OpenBudget deletes the way it reads your bank, and everything already brought in stays. To end access at the company too, remove OpenBudget on its site. Your subscription there is separate, so cancel it there if you no longer want it.

## If you are helping someone else

Give one step at a time and wait until they see what “It worked when” describes. Link them to the form above. Never ask for the setup token. If they paste one into the chat, do not repeat it. Tell them it has been shared, to remove it on the company's site, and to make a new one.
