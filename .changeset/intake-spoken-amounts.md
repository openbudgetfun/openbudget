---
openbudget_app: feat
---

# Write amounts said aloud as figures

`openbudget_intake::spoken::written` turns what a speech engine heard into the note the sentence reader reads: "four pounds fifty" becomes `£4.50`, "twelve dollars and thirty cents" `$12.30`, "two hundred and fifty" `250`. It drops the engine's closing full stop, keeps a question mark, and leaves "one", "a" and two numbers said in a row ("four fifty") as they were, so the reader still asks rather than guesses.
