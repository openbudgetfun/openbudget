-- Synthetic tables only. Validate the 15 uniqueness rules and 44 references
-- between application tables in the converted schemas after bulk loading.
-- Historical identity references are checked against the separate mapping.
DO $$
DECLARE r record;
BEGIN
 IF current_database() !~ '^synthetic_cutover_[0-9a-f]{32}$' OR current_user<>'synthetic'
 THEN RAISE EXCEPTION 'use a new synthetic database'; END IF;
 FOR r IN SELECT * FROM (VALUES
  ('account','plaidConnectionId plaidAccountId'),('account','ledgerAccountId'),
  ('budget_template_line','templateId envelopeId'),('entity_member','entityId userId'),
  ('envelope_goal','envelopeId'),('journal','sourceTransactionId sourceRevision'),
  ('journal_line','journalId lineNumber'),('ledger_account','entityId code'),
  ('ledger_account','entityId systemRole'),('ledger_period_lock','entityId'),
  ('monthly_allocation','envelopeId month'),('payee','entityId name'),
  ('transaction','accountId externalId'),('transfer','fromTransactionId'),('transfer','toTransactionId')
 ) AS keys(kind,cols) LOOP
   EXECUTE format('ALTER TABLE recovery_copy.%I ADD UNIQUE (%s)',r.kind,
     (SELECT string_agg(quote_ident(x),', ') FROM unnest(string_to_array(r.cols,' ')) x));
 END LOOP;
 FOR r IN SELECT kind,field,'entity' AS parent,'CASCADE' AS action
   FROM pg_temp.field_spec WHERE field='entityId'
   UNION ALL SELECT * FROM (VALUES
     ('account','institutionId','institution','SET NULL'),
     ('account','plaidConnectionId','plaid_connection','SET NULL'),
     ('account','ledgerAccountId','ledger_account','NO ACTION'),
     ('agent_message','conversationId','agent_conversation','CASCADE'),
     ('budget_template_line','templateId','budget_template','CASCADE'),
     ('budget_template_line','envelopeId','envelope','CASCADE'),
     ('entity','linkedPersonalEntityId','entity','SET NULL'),
     ('envelope','categoryId','category','NO ACTION'),
     ('envelope','defaultLedgerAccountId','ledger_account','SET NULL'),
     ('envelope_goal','envelopeId','envelope','CASCADE'),
     ('journal','reversalOfJournalId','journal','NO ACTION'),
     ('journal_line','journalId','journal','CASCADE'),
     ('journal_line','ledgerAccountId','ledger_account','NO ACTION'),
     ('life_goal','envelopeId','envelope','SET NULL'),
     ('monthly_allocation','envelopeId','envelope','CASCADE'),
     ('recurring_transaction','accountId','account','CASCADE'),
     ('recurring_transaction','payeeId','payee','SET NULL'),
     ('recurring_transaction','envelopeId','envelope','SET NULL'),
     ('transaction','accountId','account','CASCADE'),
     ('transaction','payeeId','payee','SET NULL'),
     ('transaction','recurringTransactionId','recurring_transaction','SET NULL'),
     ('transaction_line','transactionId','transaction','CASCADE'),
     ('transaction_line','envelopeId','envelope','NO ACTION'),
     ('transaction_line','ledgerAccountId','ledger_account','NO ACTION'),
     ('transfer','fromTransactionId','transaction','CASCADE'),
     ('transfer','toTransactionId','transaction','CASCADE')
   ) AS fk(kind,field,parent,action)
 LOOP
   EXECUTE format('ALTER TABLE recovery_copy.%I ADD FOREIGN KEY (%I) REFERENCES recovery_copy.%I(id) ON DELETE %s',
                  r.kind,r.field,r.parent,r.action);
 END LOOP;
END $$;
