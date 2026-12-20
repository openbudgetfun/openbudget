---
openbudget: security
---

# Keep every native write and read inside the caller's own budget

The native backend now proves a caller may use the budget a row belongs to before it reads or changes that row, and refuses any id from another budget inside a write. MCP tools (`set_transaction_tax_category`, `set_envelope_goal`, `create_transaction`, `create_transfer`, `create_recurring`, `create_envelope`, `assign_money`, `move_money`, `show_view`), applying a Money guide proposal, receipt attachment, document links, journal source transactions, invoice contacts and invoice payments all answer "not found" for another budget's id and leave its rows untouched.

Roles follow the earlier server's table again: the owner may do everything, an admin everything but the owner-only tasks, an editor reads and moves money, an accountant reads and keeps the books (journals, period locks, invoices, tax coding, journal receipts), and a viewer only reads. Before, admins and accountants were treated as viewers and editors could keep the books.
