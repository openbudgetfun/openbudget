---
openbudget: chore
---

# Say why a signed iPhone build failed

The `ios-store` workflow now names the reason a signed build failed instead of only saying that it did. It prints recognised errors made of an allow-listed set of words, masks everything else, and still never prints or uploads the raw build log. The iOS store tests now run in CI.
