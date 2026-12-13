/* AUTOMATICALLY GENERATED CODE DO NOT MODIFY */
/*   To generate run: "serverpod generate"    */

// ignore_for_file: implementation_imports
// ignore_for_file: library_private_types_in_public_api
// ignore_for_file: non_constant_identifier_names
// ignore_for_file: public_member_api_docs
// ignore_for_file: type_literal_in_constant_pattern
// ignore_for_file: use_super_parameters
// ignore_for_file: invalid_use_of_internal_member
// ignore_for_file: dead_code, unnecessary_type_check

// ignore_for_file: no_leading_underscores_for_library_prefixes
import 'package:openbudget_core/openbudget_core.dart' as _ifz8weqz;
import 'package:openbudget_server/src/generated/accounts/account.dart'
    as _i3fh9aci;
import 'package:openbudget_server/src/generated/accounts/account_valuation.dart'
    as _itqzh2rv;
import 'package:openbudget_server/src/generated/agent/agent_conversation.dart'
    as _ihq3j0fx;
import 'package:openbudget_server/src/generated/agent/agent_message.dart'
    as _ixbh63dx;
import 'package:openbudget_server/src/generated/agent/agent_proposal.dart'
    as _iqa5uoc4;
import 'package:openbudget_server/src/generated/agent/mcp/agent_access_token_view.dart'
    as _i8fy0qox;
import 'package:openbudget_server/src/generated/agent/oauth/agent_connection_view.dart'
    as _i4bsd5ox;
import 'package:openbudget_server/src/generated/audit/audit_event.dart'
    as _ictk02ka;
import 'package:openbudget_server/src/generated/budget/allocation_input.dart'
    as _inwbkajl;
import 'package:openbudget_server/src/generated/budget/budget_month_summary.dart'
    as _ipz3w5am;
import 'package:openbudget_server/src/generated/budget_templates/budget_template.dart'
    as _ihbdj8p6;
import 'package:openbudget_server/src/generated/budget_templates/budget_template_line.dart'
    as _iz4ekkcc;
import 'package:openbudget_server/src/generated/categories/category.dart'
    as _iwlneq7u;
import 'package:openbudget_server/src/generated/data_import/data_import.dart'
    as _ijr5552g;
import 'package:openbudget_server/src/generated/entities/entity.dart'
    as _if2ry2np;
import 'package:openbudget_server/src/generated/entities/entity_summary_view.dart'
    as _im3neacv;
import 'package:openbudget_server/src/generated/envelope_goals/envelope_goal.dart'
    as _iuyjld9f;
import 'package:openbudget_server/src/generated/envelopes/envelope.dart'
    as _igwnqatb;
import 'package:openbudget_server/src/generated/goals/life_goal_view.dart'
    as _il4qra11;
import 'package:openbudget_server/src/generated/imagine/imagined_scenario.dart'
    as _id1312js;
import 'package:openbudget_server/src/generated/institutions/institution.dart'
    as _izagyfe8;
import 'package:openbudget_server/src/generated/invoices/contact.dart'
    as _ikhzwrbf;
import 'package:openbudget_server/src/generated/invoices/expected_invoice_income_view.dart'
    as _ifao5zfc;
import 'package:openbudget_server/src/generated/ledger/journal.dart'
    as _ixvlhhyv;
import 'package:openbudget_server/src/generated/ledger/journal_line.dart'
    as _icjh3b69;
import 'package:openbudget_server/src/generated/ledger/journal_line_input.dart'
    as _in0sxdux;
import 'package:openbudget_server/src/generated/ledger/ledger_account.dart'
    as _iab1c098;
import 'package:openbudget_server/src/generated/members/entity_invite_view.dart'
    as _iaw2v62h;
import 'package:openbudget_server/src/generated/members/entity_member_view.dart'
    as _imay763y;
import 'package:openbudget_server/src/generated/notices/notice.dart'
    as _ild31pb0;
import 'package:openbudget_server/src/generated/payees/payee.dart' as _i2xhh3nq;
import 'package:openbudget_server/src/generated/plaid/plaid_connection.dart'
    as _iyqk0wcc;
import 'package:openbudget_server/src/generated/purchase/life_preference.dart'
    as _iuwummlr;
import 'package:openbudget_server/src/generated/receipts/document_link_view.dart'
    as _i3sluuic;
import 'package:openbudget_server/src/generated/receipts/inbox_receipt.dart'
    as _ipwwe7l2;
import 'package:openbudget_server/src/generated/receipts/receipt_summary.dart'
    as _izp0nooj;
import 'package:openbudget_server/src/generated/recurring_transactions/recurring_transaction.dart'
    as _i6lbncsb;
import 'package:openbudget_server/src/generated/reports/spending_row.dart'
    as _ijvd4zl8;
import 'package:openbudget_server/src/generated/tax/tax_category_view.dart'
    as _i687t6y5;
import 'package:openbudget_server/src/generated/tax/tax_deadline_view.dart'
    as _i5r4fio6;
import 'package:openbudget_server/src/generated/transaction_rules/transaction_rule.dart'
    as _i4wqhpw2;
import 'package:openbudget_server/src/generated/transactions/import_row.dart'
    as _iyod81ld;
import 'package:openbudget_server/src/generated/transactions/transaction_view.dart'
    as _iw07wj0h;
import 'package:openbudget_server/src/generated/wallets/wallet.dart'
    as _igcr1vxe;
import 'package:openbudget_server/src/generated/wallets/wallet_holding.dart'
    as _icu5m6lt;
import 'package:openbudget_server/src/generated/wallets/wallet_network_state.dart'
    as _inqpauom;
import 'package:openbudget_server/src/generated/wallets/wallet_tax_year_summary.dart'
    as _ilgsya0a;
import 'package:openbudget_server/src/generated/wallets/wallet_transaction.dart'
    as _imzwq91q;
import 'package:serverpod/protocol.dart' as _isp;
import 'package:serverpod/serverpod.dart' as _is;
import 'package:serverpod_auth_core_server/serverpod_auth_core_server.dart'
    as _iacs;
import 'package:serverpod_auth_idp_server/serverpod_auth_idp_server.dart'
    as _iais;

import 'accounts/account.dart' as _iz2jf14v;
import 'accounts/account_balances_view.dart' as _i53yl4yp;
import 'accounts/account_valuation.dart' as _i87oqvv1;
import 'accounts/valuation_source.dart' as _ig9cy6ku;
import 'agent/agent_citation.dart' as _i8g2gx4m;
import 'agent/agent_conversation.dart' as _isfmgqgu;
import 'agent/agent_event.dart' as _i769eo9u;
import 'agent/agent_event_kind.dart' as _iyhb15ax;
import 'agent/agent_message.dart' as _inwxyid7;
import 'agent/agent_message_role.dart' as _iy2njbiw;
import 'agent/agent_proposal.dart' as _iqh65hzq;
import 'agent/agent_proposal_kind.dart' as _idxyy01n;
import 'agent/agent_proposal_status.dart' as _iksk16ej;
import 'agent/agent_provider.dart' as _ic667156;
import 'agent/agent_provider_settings.dart' as _ipqgbdtd;
import 'agent/agent_provider_settings_view.dart' as _i0760q1h;
import 'agent/agent_usage_purpose.dart' as _i4sa9v23;
import 'agent/agent_usage_record.dart' as _igo4k2bu;
import 'agent/agent_usage_reservation.dart' as _ivok33cy;
import 'agent/agent_usage_reservation_state.dart' as _iw3znqik;
import 'agent/agent_usage_view.dart' as _ipqjijih;
import 'agent/mcp/agent_access_token.dart' as _i8betnj7;
import 'agent/mcp/agent_access_token_created.dart' as _iis6jewo;
import 'agent/mcp/agent_access_token_view.dart' as _i4mcrc97;
import 'agent/oauth/agent_access_level.dart' as _ijwp5oh1;
import 'agent/oauth/agent_connection_view.dart' as _iv8rgh56;
import 'agent/oauth/agent_oauth_client.dart' as _iqz7b7iz;
import 'agent/oauth/agent_oauth_consent_view.dart' as _iuu4nkml;
import 'agent/oauth/agent_oauth_decision.dart' as _ij3qsi27;
import 'agent/oauth/agent_oauth_grant.dart' as _ics6i9qq;
import 'agent/oauth/agent_oauth_registration.dart' as _i0r4x05k;
import 'agent/oauth/agent_oauth_request.dart' as _ijin0210;
import 'agent/views/agent_view.dart' as _iufeehk4;
import 'agent/views/agent_view_document.dart' as _i09068cv;
import 'audit/audit_action.dart' as _iqje9mi5;
import 'audit/audit_event.dart' as _ijhj7cd7;
import 'audit/audit_subject.dart' as _i2sn5a56;
import 'billing/entitlement.dart' as _iq2w1sa5;
import 'billing/entitlement_source.dart' as _ipnf4x0i;
import 'billing/entitlement_status.dart' as _imqwzx9j;
import 'billing/solana_billing_challenge.dart' as _iw7l0hzr;
import 'billing/solana_plan_view.dart' as _iwxkomal;
import 'billing/stripe_customer.dart' as _in1nt6tx;
import 'budget/allocation_input.dart' as _iouaddet;
import 'budget/budget_month_summary.dart' as _ixyov90t;
import 'budget/budget_month_view.dart' as _ihanl5km;
import 'budget/envelope_month_view.dart' as _ii8h2sft;
import 'budget_templates/budget_template.dart' as _i01fne9j;
import 'budget_templates/budget_template_line.dart' as _iagnrffn;
import 'categories/category.dart' as _iwxpkdmg;
import 'common/confidence.dart' as _i4zfq652;
import 'common/sync_status.dart' as _iynfhhr3;
import 'data_import/data_import.dart' as _ifkkj8i4;
import 'data_import/data_import_account_view.dart' as _ioc0mxum;
import 'data_import/data_import_blob.dart' as _ilr4dxr8;
import 'data_import/data_import_link.dart' as _ivweouxc;
import 'data_import/data_import_note.dart' as _iwmwzzqo;
import 'data_import/data_import_progress.dart' as _iyla2pog;
import 'data_import/data_import_source.dart' as _in514vlh;
import 'data_import/data_import_status.dart' as _i7poheen;
import 'data_import/data_import_summary.dart' as _iilszce7;
import 'data_import/ynab_plan_choice.dart' as _i0pgdgto;
import 'data_import/ynab_plan_list.dart' as _i8zowsb0;
import 'entities/change_scope.dart' as _i03vgs6n;
import 'entities/entity.dart' as _iamyw1yn;
import 'entities/entity_changed_event.dart' as _is12mxpv;
import 'entities/entity_summary_view.dart' as _ihqn2h4c;
import 'envelope_goals/envelope_goal.dart' as _ifl4yivq;
import 'envelope_goals/envelope_goal_kind.dart' as _i61aeoqs;
import 'envelopes/envelope.dart' as _ikt21dfw;
import 'exceptions/agent_allowance_exhausted_exception.dart' as _iozei2bz;
import 'exceptions/agent_provider_exception.dart' as _iurccglg;
import 'exceptions/agent_provider_unavailable_exception.dart' as _i6p28blo;
import 'exceptions/authentication_required_exception.dart' as _io2kod1y;
import 'exceptions/billing_provider_exception.dart' as _i9zkhl6f;
import 'exceptions/billing_rail_unavailable_exception.dart' as _i5kq7itn;
import 'exceptions/entitlement_required_exception.dart' as _ik3lny6q;
import 'exceptions/forbidden_exception.dart' as _iha6yc5u;
import 'exceptions/fx_rate_unavailable_exception.dart' as _if5umnl3;
import 'exceptions/journal_draft_changed_exception.dart' as _i2i3p91c;
import 'exceptions/not_found_exception.dart' as _izob2ctl;
import 'exceptions/tax_rules_unavailable_exception.dart' as _i4yu9vcq;
import 'exceptions/validation_exception.dart' as _igpdbyom;
import 'exceptions/wallet_preview_rate_limited_exception.dart' as _i4nmh6wd;
import 'future_calls_generated_models/fx_backfill_future_call_fetch_model.dart'
    as _iuflqeka;
import 'fx_rates/fx_latest_snapshot.dart' as _i8cxakqz;
import 'fx_rates/fx_provider.dart' as _ifsg8hc8;
import 'fx_rates/fx_quote_view.dart' as _i8bj7347;
import 'fx_rates/fx_rate.dart' as _i46rvf1t;
import 'fx_rates/fx_rate_quote.dart' as _i15udi7x;
import 'goals/goal_adjustment_view.dart' as _idawswl5;
import 'goals/goal_illustration_view.dart' as _ilbew294;
import 'goals/goal_input_view.dart' as _iyudl84j;
import 'goals/goal_plan_request.dart' as _iwzo9jpi;
import 'goals/goal_plan_view.dart' as _ijwnnn4s;
import 'goals/goal_source_view.dart' as _iekkgp9q;
import 'goals/goal_start_view.dart' as _ikln8egz;
import 'goals/goal_suggestion_view.dart' as _ifxkkcvq;
import 'goals/goal_template_view.dart' as _in12f4ex;
import 'goals/income_idea_view.dart' as _ii4xxxef;
import 'goals/income_ideas_view.dart' as _iinxg4w7;
import 'goals/life_goal.dart' as _i629rbc4;
import 'goals/life_goal_kind.dart' as _igjfd3zu;
import 'goals/life_goal_view.dart' as _i2pfdkbh;
import 'goals/pay_benchmark_view.dart' as _i2mb1wlt;
import 'goals/spending_question_view.dart' as _i1zxd9tk;
import 'imagine/big_cost_outcome_view.dart' as _ij92xyhg;
import 'imagine/imagine_change_kind.dart' as _idiirwo5;
import 'imagine/imagine_choice_view.dart' as _ib3d4r3h;
import 'imagine/imagine_idea_view.dart' as _iuz810ds;
import 'imagine/imagine_input_view.dart' as _ihuj3vhi;
import 'imagine/imagine_request.dart' as _i09en1d1;
import 'imagine/imagine_source_view.dart' as _iyhanjym;
import 'imagine/imagine_start_view.dart' as _i4xkrujn;
import 'imagine/imagine_work_kind.dart' as _i8mm9rke;
import 'imagine/imagined_budget_line_view.dart' as _il7d0tzo;
import 'imagine/imagined_change_input.dart' as _izov5ds2;
import 'imagine/imagined_future_view.dart' as _i4nrenbm;
import 'imagine/imagined_scenario.dart' as _iq8v6nbp;
import 'imagine/imagined_year_view.dart' as _ieh0yveh;
import 'imagine/take_home_line_view.dart' as _ird5tc3p;
import 'imagine/take_home_view.dart' as _ivnlubr4;
import 'institutions/institution.dart' as _ikgmcjq7;
import 'institutions/institution_location.dart' as _iclizrec;
import 'invoices/contact.dart' as _irktx9wy;
import 'invoices/contact_input.dart' as _ieo52hxk;
import 'invoices/expected_invoice_income_view.dart' as _i90qtcko;
import 'invoices/invoice.dart' as _ito1mt8v;
import 'invoices/invoice_currency_total_view.dart' as _iboc36sz;
import 'invoices/invoice_delivery.dart' as _icczakah;
import 'invoices/invoice_delivery_kind.dart' as _iuovx7io;
import 'invoices/invoice_display_state.dart' as _ifje9e7g;
import 'invoices/invoice_draft_input.dart' as _ifpoms2i;
import 'invoices/invoice_line.dart' as _ip0bsqst;
import 'invoices/invoice_line_input.dart' as _i0iogayq;
import 'invoices/invoice_line_tax_kind.dart' as _iiutgdz3;
import 'invoices/invoice_list_item.dart' as _ihl8cxh6;
import 'invoices/invoice_list_view.dart' as _izc8j32w;
import 'invoices/invoice_payment.dart' as _inch4yaj;
import 'invoices/invoice_profile.dart' as _iuf7ady8;
import 'invoices/invoice_profile_input.dart' as _i4ohtbm3;
import 'invoices/invoice_profile_view.dart' as _ieagfwzz;
import 'invoices/invoice_source.dart' as _iis47blz;
import 'invoices/invoice_status.dart' as _it9d6hm1;
import 'invoices/invoice_tax_rounding_method.dart' as _ixlwp6px;
import 'invoices/invoice_tax_summary_view.dart' as _isoresp1;
import 'invoices/invoice_view.dart' as _ijzylexe;
import 'ledger/journal.dart' as _iqqjzj2w;
import 'ledger/journal_draft_confirmation.dart' as _ir2x9nup;
import 'ledger/journal_line.dart' as _i6l0fo54;
import 'ledger/journal_line_input.dart' as _id7zp91q;
import 'ledger/ledger_account.dart' as _ivazbnnp;
import 'ledger/ledger_period_lock.dart' as _i7t4btg4;
import 'ledger/trial_balance_row_view.dart' as _i5gsx3ds;
import 'ledger/trial_balance_view.dart' as _i7q128aw;
import 'members/entity_invite.dart' as _it063edt;
import 'members/entity_invite_created.dart' as _i8sv94iu;
import 'members/entity_invite_preview.dart' as _irsb8bau;
import 'members/entity_invite_view.dart' as _i4ixpnmw;
import 'members/entity_member.dart' as _i13bpocy;
import 'members/entity_member_view.dart' as _iiz42416;
import 'members/entity_role.dart' as _iu532oub;
import 'monthly_allocations/monthly_allocation.dart' as _igdgld5u;
import 'notices/fine_review_currency_view.dart' as _itjvsy9x;
import 'notices/fine_review_line_view.dart' as _iyx840oh;
import 'notices/fine_review_view.dart' as _imxwk3jt;
import 'notices/notice.dart' as _is7ha23q;
import 'notices/notice_draft.dart' as _i96lg6oj;
import 'payees/payee.dart' as _ignezpci;
import 'plaid/plaid_connection.dart' as _i1vmvtrm;
import 'private_ai/private_ai_status.dart' as _ikix5u8n;
import 'private_ai/private_guide.dart' as _i1bis6rt;
import 'projects/project_draft.dart' as _izdveuq1;
import 'projects/purchase_decision.dart' as _iihbx3e0;
import 'projects/purchase_reference.dart' as _is2plg7u;
import 'purchase/car_finance_type.dart' as _i4nn7aei;
import 'purchase/car_option_input.dart' as _izfz06qu;
import 'purchase/car_option_view.dart' as _icz5q7ga;
import 'purchase/car_plan_request.dart' as _i5ydv691;
import 'purchase/car_plan_view.dart' as _il3cvcn4;
import 'purchase/equity_point_view.dart' as _ixabveh2;
import 'purchase/growth_case_view.dart' as _i979ko1h;
import 'purchase/home_buyer_kind.dart' as _ioqywhyt;
import 'purchase/home_plan_request.dart' as _i78n6aiq;
import 'purchase/home_plan_view.dart' as _ij05ws5f;
import 'purchase/house_price_trend_view.dart' as _i8gtg4qz;
import 'purchase/life_preference.dart' as _iwqk2tdt;
import 'purchase/life_preference_topic.dart' as _i5peq1ex;
import 'purchase/mortgage_repayment.dart' as _iz099vkq;
import 'purchase/plan_check_view.dart' as _imjs2tlg;
import 'purchase/plan_cut_view.dart' as _icofyg6a;
import 'purchase/plan_month_view.dart' as _i5ormlco;
import 'purchase/plan_source_view.dart' as _iyfyb9wr;
import 'purchase/purchase_reason_input.dart' as _i30oj5nz;
import 'purchase/purchase_what_if_view.dart' as _ii8b7mab;
import 'purchase/rent_buy_point_view.dart' as _iejetk6y;
import 'purchase/weighed_reason_view.dart' as _itj5zk3r;
import 'receipts/document_link.dart' as _ip5o2cwz;
import 'receipts/document_link_view.dart' as _iuncjqc9;
import 'receipts/document_reading.dart' as _ircl2kf6;
import 'receipts/document_suggestion.dart' as _inylos9v;
import 'receipts/inbox_receipt.dart' as _i040jp58;
import 'receipts/receipt_attachment.dart' as _it5m4ofp;
import 'receipts/receipt_review.dart' as _iuhpjei8;
import 'receipts/receipt_suggestions.dart' as _iumxv1y0;
import 'receipts/receipt_summary.dart' as _ifyspefa;
import 'receipts/receipt_upload.dart' as _ibo9yrww;
import 'recurring_transactions/recurring_transaction.dart' as _i9is7zb8;
import 'reports/crypto_breakdown_grouping.dart' as _i9t71w04;
import 'reports/crypto_breakdown_row.dart' as _id3mj5jh;
import 'reports/crypto_breakdown_view.dart' as _ivz6et46;
import 'reports/net_worth_account_row.dart' as _ieg4kkwo;
import 'reports/net_worth_currency_row.dart' as _if6ke1e2;
import 'reports/net_worth_entity_row.dart' as _i2p47r1m;
import 'reports/net_worth_granularity.dart' as _iiyi1fdi;
import 'reports/net_worth_history_view.dart' as _izpykydm;
import 'reports/net_worth_point.dart' as _ihwosu5p;
import 'reports/net_worth_view.dart' as _idk5va87;
import 'reports/report_grouping.dart' as _ijpgwwdu;
import 'reports/spending_row.dart' as _ikppksh7;
import 'settings/user_settings.dart' as _i99f9doz;
import 'tax/tax_band_slice_view.dart' as _ic4zfx3b;
import 'tax/tax_category_view.dart' as _iv5oayw3;
import 'tax/tax_deadline_view.dart' as _i63eatye;
import 'tax/tax_figure_view.dart' as _ixm9q9lk;
import 'tax/tax_liability_view.dart' as _ivss6b81;
import 'tax/tax_opportunity_view.dart' as _iuft4v7q;
import 'tax/tax_profile.dart' as _i20z9jax;
import 'tax/tax_report_line_view.dart' as _i6llsezf;
import 'tax/tax_report_view.dart' as _inb54q20;
import 'tax/tax_rule_caveat_view.dart' as _i97pej5a;
import 'tax/tax_summary_category_total_view.dart' as _ilbx4erh;
import 'tax/tax_summary_fx_note_view.dart' as _iok5qj2e;
import 'tax/tax_summary_sales_tax_quarter_view.dart' as _it9yyajv;
import 'tax/tax_summary_sales_tax_rate_view.dart' as _iabhnw50;
import 'tax/tax_summary_view.dart' as _i5jsilqj;
import 'tax/tax_summary_wallet_view.dart' as _ij9k0z9z;
import 'transaction_rules/transaction_rule.dart' as _i6dj6ji0;
import 'transactions/import_result.dart' as _ibzcfs2k;
import 'transactions/import_row.dart' as _isp6bezg;
import 'transactions/reconcile_result.dart' as _igokbqfh;
import 'transactions/transaction.dart' as _iqhl4hru;
import 'transactions/transaction_flag.dart' as _i4fvctax;
import 'transactions/transaction_input.dart' as _ipd1rac6;
import 'transactions/transaction_kind.dart' as _ioneruif;
import 'transactions/transaction_line.dart' as _ipio7ws3;
import 'transactions/transaction_line_input.dart' as _imsv7m6w;
import 'transactions/transaction_page.dart' as _i7f3q91r;
import 'transactions/transaction_query.dart' as _ioinkgwn;
import 'transactions/transaction_status.dart' as _i3rynkdl;
import 'transactions/transaction_view.dart' as _ilixdhed;
import 'transactions/transfer.dart' as _ign516jt;
import 'transactions/transfer_input.dart' as _iah0rmrk;
import 'transactions/transfer_peer_view.dart' as _i3n9n3ej;
import 'wallets/asset_price.dart' as _iw6q2afx;
import 'wallets/holding_position.dart' as _iq0sbxsc;
import 'wallets/price_quality.dart' as _i6j30n20;
import 'wallets/price_source.dart' as _iu1a5mev;
import 'wallets/spam_verdict.dart' as _i4uehszw;
import 'wallets/wallet.dart' as _ilu5i0rn;
import 'wallets/wallet_holding.dart' as _iqqppnaa;
import 'wallets/wallet_network_state.dart' as _i73xhbar;
import 'wallets/wallet_preview.dart' as _iuw2colh;
import 'wallets/wallet_preview_network.dart' as _icbqx9y3;
import 'wallets/wallet_preview_rate_window.dart' as _iq3dotek;
import 'wallets/wallet_sync_result.dart' as _ipdq2p58;
import 'wallets/wallet_tax_year_summary.dart' as _ivsmsmw6;
import 'wallets/wallet_transaction.dart' as _i6m1jx15;
export 'accounts/account.dart';
export 'accounts/account_balances_view.dart';
export 'accounts/account_valuation.dart';
export 'accounts/valuation_source.dart';
export 'agent/agent_citation.dart';
export 'agent/agent_conversation.dart';
export 'agent/agent_event.dart';
export 'agent/agent_event_kind.dart';
export 'agent/agent_message.dart';
export 'agent/agent_message_role.dart';
export 'agent/agent_proposal.dart';
export 'agent/agent_proposal_kind.dart';
export 'agent/agent_proposal_status.dart';
export 'agent/agent_provider.dart';
export 'agent/agent_provider_settings.dart';
export 'agent/agent_provider_settings_view.dart';
export 'agent/agent_usage_purpose.dart';
export 'agent/agent_usage_record.dart';
export 'agent/agent_usage_reservation.dart';
export 'agent/agent_usage_reservation_state.dart';
export 'agent/agent_usage_view.dart';
export 'agent/mcp/agent_access_token.dart';
export 'agent/mcp/agent_access_token_created.dart';
export 'agent/mcp/agent_access_token_view.dart';
export 'agent/oauth/agent_access_level.dart';
export 'agent/oauth/agent_connection_view.dart';
export 'agent/oauth/agent_oauth_client.dart';
export 'agent/oauth/agent_oauth_consent_view.dart';
export 'agent/oauth/agent_oauth_decision.dart';
export 'agent/oauth/agent_oauth_grant.dart';
export 'agent/oauth/agent_oauth_registration.dart';
export 'agent/oauth/agent_oauth_request.dart';
export 'agent/views/agent_view.dart';
export 'agent/views/agent_view_document.dart';
export 'audit/audit_action.dart';
export 'audit/audit_event.dart';
export 'audit/audit_subject.dart';
export 'billing/entitlement.dart';
export 'billing/entitlement_source.dart';
export 'billing/entitlement_status.dart';
export 'billing/solana_billing_challenge.dart';
export 'billing/solana_plan_view.dart';
export 'billing/stripe_customer.dart';
export 'budget/allocation_input.dart';
export 'budget/budget_month_summary.dart';
export 'budget/budget_month_view.dart';
export 'budget/envelope_month_view.dart';
export 'budget_templates/budget_template.dart';
export 'budget_templates/budget_template_line.dart';
export 'categories/category.dart';
export 'common/confidence.dart';
export 'common/sync_status.dart';
export 'data_import/data_import.dart';
export 'data_import/data_import_account_view.dart';
export 'data_import/data_import_blob.dart';
export 'data_import/data_import_link.dart';
export 'data_import/data_import_note.dart';
export 'data_import/data_import_progress.dart';
export 'data_import/data_import_source.dart';
export 'data_import/data_import_status.dart';
export 'data_import/data_import_summary.dart';
export 'data_import/ynab_plan_choice.dart';
export 'data_import/ynab_plan_list.dart';
export 'entities/change_scope.dart';
export 'entities/entity.dart';
export 'entities/entity_changed_event.dart';
export 'entities/entity_summary_view.dart';
export 'envelope_goals/envelope_goal.dart';
export 'envelope_goals/envelope_goal_kind.dart';
export 'envelopes/envelope.dart';
export 'exceptions/agent_allowance_exhausted_exception.dart';
export 'exceptions/agent_provider_exception.dart';
export 'exceptions/agent_provider_unavailable_exception.dart';
export 'exceptions/authentication_required_exception.dart';
export 'exceptions/billing_provider_exception.dart';
export 'exceptions/billing_rail_unavailable_exception.dart';
export 'exceptions/entitlement_required_exception.dart';
export 'exceptions/forbidden_exception.dart';
export 'exceptions/fx_rate_unavailable_exception.dart';
export 'exceptions/journal_draft_changed_exception.dart';
export 'exceptions/not_found_exception.dart';
export 'exceptions/tax_rules_unavailable_exception.dart';
export 'exceptions/validation_exception.dart';
export 'exceptions/wallet_preview_rate_limited_exception.dart';
export 'fx_rates/fx_latest_snapshot.dart';
export 'fx_rates/fx_provider.dart';
export 'fx_rates/fx_quote_view.dart';
export 'fx_rates/fx_rate.dart';
export 'fx_rates/fx_rate_quote.dart';
export 'goals/goal_adjustment_view.dart';
export 'goals/goal_illustration_view.dart';
export 'goals/goal_input_view.dart';
export 'goals/goal_plan_request.dart';
export 'goals/goal_plan_view.dart';
export 'goals/goal_source_view.dart';
export 'goals/goal_start_view.dart';
export 'goals/goal_suggestion_view.dart';
export 'goals/goal_template_view.dart';
export 'goals/income_idea_view.dart';
export 'goals/income_ideas_view.dart';
export 'goals/life_goal.dart';
export 'goals/life_goal_kind.dart';
export 'goals/life_goal_view.dart';
export 'goals/pay_benchmark_view.dart';
export 'goals/spending_question_view.dart';
export 'imagine/big_cost_outcome_view.dart';
export 'imagine/imagine_change_kind.dart';
export 'imagine/imagine_choice_view.dart';
export 'imagine/imagine_idea_view.dart';
export 'imagine/imagine_input_view.dart';
export 'imagine/imagine_request.dart';
export 'imagine/imagine_source_view.dart';
export 'imagine/imagine_start_view.dart';
export 'imagine/imagine_work_kind.dart';
export 'imagine/imagined_budget_line_view.dart';
export 'imagine/imagined_change_input.dart';
export 'imagine/imagined_future_view.dart';
export 'imagine/imagined_scenario.dart';
export 'imagine/imagined_year_view.dart';
export 'imagine/take_home_line_view.dart';
export 'imagine/take_home_view.dart';
export 'institutions/institution.dart';
export 'institutions/institution_location.dart';
export 'invoices/contact.dart';
export 'invoices/contact_input.dart';
export 'invoices/expected_invoice_income_view.dart';
export 'invoices/invoice.dart';
export 'invoices/invoice_currency_total_view.dart';
export 'invoices/invoice_delivery.dart';
export 'invoices/invoice_delivery_kind.dart';
export 'invoices/invoice_display_state.dart';
export 'invoices/invoice_draft_input.dart';
export 'invoices/invoice_line.dart';
export 'invoices/invoice_line_input.dart';
export 'invoices/invoice_line_tax_kind.dart';
export 'invoices/invoice_list_item.dart';
export 'invoices/invoice_list_view.dart';
export 'invoices/invoice_payment.dart';
export 'invoices/invoice_profile.dart';
export 'invoices/invoice_profile_input.dart';
export 'invoices/invoice_profile_view.dart';
export 'invoices/invoice_source.dart';
export 'invoices/invoice_status.dart';
export 'invoices/invoice_tax_rounding_method.dart';
export 'invoices/invoice_tax_summary_view.dart';
export 'invoices/invoice_view.dart';
export 'ledger/journal.dart';
export 'ledger/journal_draft_confirmation.dart';
export 'ledger/journal_line.dart';
export 'ledger/journal_line_input.dart';
export 'ledger/ledger_account.dart';
export 'ledger/ledger_period_lock.dart';
export 'ledger/trial_balance_row_view.dart';
export 'ledger/trial_balance_view.dart';
export 'members/entity_invite.dart';
export 'members/entity_invite_created.dart';
export 'members/entity_invite_preview.dart';
export 'members/entity_invite_view.dart';
export 'members/entity_member.dart';
export 'members/entity_member_view.dart';
export 'members/entity_role.dart';
export 'monthly_allocations/monthly_allocation.dart';
export 'notices/fine_review_currency_view.dart';
export 'notices/fine_review_line_view.dart';
export 'notices/fine_review_view.dart';
export 'notices/notice.dart';
export 'notices/notice_draft.dart';
export 'payees/payee.dart';
export 'plaid/plaid_connection.dart';
export 'private_ai/private_ai_status.dart';
export 'private_ai/private_guide.dart';
export 'projects/project_draft.dart';
export 'projects/purchase_decision.dart';
export 'projects/purchase_reference.dart';
export 'purchase/car_finance_type.dart';
export 'purchase/car_option_input.dart';
export 'purchase/car_option_view.dart';
export 'purchase/car_plan_request.dart';
export 'purchase/car_plan_view.dart';
export 'purchase/equity_point_view.dart';
export 'purchase/growth_case_view.dart';
export 'purchase/home_buyer_kind.dart';
export 'purchase/home_plan_request.dart';
export 'purchase/home_plan_view.dart';
export 'purchase/house_price_trend_view.dart';
export 'purchase/life_preference.dart';
export 'purchase/life_preference_topic.dart';
export 'purchase/mortgage_repayment.dart';
export 'purchase/plan_check_view.dart';
export 'purchase/plan_cut_view.dart';
export 'purchase/plan_month_view.dart';
export 'purchase/plan_source_view.dart';
export 'purchase/purchase_reason_input.dart';
export 'purchase/purchase_what_if_view.dart';
export 'purchase/rent_buy_point_view.dart';
export 'purchase/weighed_reason_view.dart';
export 'receipts/document_link.dart';
export 'receipts/document_link_view.dart';
export 'receipts/document_reading.dart';
export 'receipts/document_suggestion.dart';
export 'receipts/inbox_receipt.dart';
export 'receipts/receipt_attachment.dart';
export 'receipts/receipt_review.dart';
export 'receipts/receipt_suggestions.dart';
export 'receipts/receipt_summary.dart';
export 'receipts/receipt_upload.dart';
export 'recurring_transactions/recurring_transaction.dart';
export 'reports/crypto_breakdown_grouping.dart';
export 'reports/crypto_breakdown_row.dart';
export 'reports/crypto_breakdown_view.dart';
export 'reports/net_worth_account_row.dart';
export 'reports/net_worth_currency_row.dart';
export 'reports/net_worth_entity_row.dart';
export 'reports/net_worth_granularity.dart';
export 'reports/net_worth_history_view.dart';
export 'reports/net_worth_point.dart';
export 'reports/net_worth_view.dart';
export 'reports/report_grouping.dart';
export 'reports/spending_row.dart';
export 'settings/user_settings.dart';
export 'tax/tax_band_slice_view.dart';
export 'tax/tax_category_view.dart';
export 'tax/tax_deadline_view.dart';
export 'tax/tax_figure_view.dart';
export 'tax/tax_liability_view.dart';
export 'tax/tax_opportunity_view.dart';
export 'tax/tax_profile.dart';
export 'tax/tax_report_line_view.dart';
export 'tax/tax_report_view.dart';
export 'tax/tax_rule_caveat_view.dart';
export 'tax/tax_summary_category_total_view.dart';
export 'tax/tax_summary_fx_note_view.dart';
export 'tax/tax_summary_sales_tax_quarter_view.dart';
export 'tax/tax_summary_sales_tax_rate_view.dart';
export 'tax/tax_summary_view.dart';
export 'tax/tax_summary_wallet_view.dart';
export 'transaction_rules/transaction_rule.dart';
export 'transactions/import_result.dart';
export 'transactions/import_row.dart';
export 'transactions/reconcile_result.dart';
export 'transactions/transaction.dart';
export 'transactions/transaction_flag.dart';
export 'transactions/transaction_input.dart';
export 'transactions/transaction_kind.dart';
export 'transactions/transaction_line.dart';
export 'transactions/transaction_line_input.dart';
export 'transactions/transaction_page.dart';
export 'transactions/transaction_query.dart';
export 'transactions/transaction_status.dart';
export 'transactions/transaction_view.dart';
export 'transactions/transfer.dart';
export 'transactions/transfer_input.dart';
export 'transactions/transfer_peer_view.dart';
export 'wallets/asset_price.dart';
export 'wallets/holding_position.dart';
export 'wallets/price_quality.dart';
export 'wallets/price_source.dart';
export 'wallets/spam_verdict.dart';
export 'wallets/wallet.dart';
export 'wallets/wallet_holding.dart';
export 'wallets/wallet_network_state.dart';
export 'wallets/wallet_preview.dart';
export 'wallets/wallet_preview_network.dart';
export 'wallets/wallet_preview_rate_window.dart';
export 'wallets/wallet_sync_result.dart';
export 'wallets/wallet_tax_year_summary.dart';
export 'wallets/wallet_transaction.dart';

class Protocol extends _is.DatabaseSerializationManager
    implements _is.DatabaseProtocolDeserializationProvider {
  Protocol._();

  factory Protocol() => _instance;

  static final Protocol _instance = Protocol._().._registerHostProtocols();

  @override
  _is.ProtocolDeserialization get deserializationMetadata =>
      _is.ProtocolDeserialization.cached(
        this,
        types: const [
          _is.getType<_iz2jf14v.Account>,
          _is.getType<_i53yl4yp.AccountBalancesView>,
          _is.getType<_i87oqvv1.AccountValuation>,
          _is.getType<_ig9cy6ku.ValuationSource>,
          _is.getType<_i8g2gx4m.AgentCitation>,
          _is.getType<_isfmgqgu.AgentConversation>,
          _is.getType<_i769eo9u.AgentEvent>,
          _is.getType<_iyhb15ax.AgentEventKind>,
          _is.getType<_inwxyid7.AgentMessage>,
          _is.getType<_iy2njbiw.AgentMessageRole>,
          _is.getType<_iqh65hzq.AgentProposal>,
          _is.getType<_idxyy01n.AgentProposalKind>,
          _is.getType<_iksk16ej.AgentProposalStatus>,
          _is.getType<_ic667156.AgentProvider>,
          _is.getType<_ipqgbdtd.AgentProviderSettings>,
          _is.getType<_i0760q1h.AgentProviderSettingsView>,
          _is.getType<_i4sa9v23.AgentUsagePurpose>,
          _is.getType<_igo4k2bu.AgentUsageRecord>,
          _is.getType<_ivok33cy.AgentUsageReservation>,
          _is.getType<_iw3znqik.AgentUsageReservationState>,
          _is.getType<_ipqjijih.AgentUsageView>,
          _is.getType<_i8betnj7.AgentAccessToken>,
          _is.getType<_iis6jewo.AgentAccessTokenCreated>,
          _is.getType<_i4mcrc97.AgentAccessTokenView>,
          _is.getType<_ijwp5oh1.AgentAccessLevel>,
          _is.getType<_iv8rgh56.AgentConnectionView>,
          _is.getType<_iqz7b7iz.AgentOAuthClient>,
          _is.getType<_iuu4nkml.AgentOAuthConsentView>,
          _is.getType<_ij3qsi27.AgentOAuthDecision>,
          _is.getType<_ics6i9qq.AgentOAuthGrant>,
          _is.getType<_i0r4x05k.AgentOAuthRegistration>,
          _is.getType<_ijin0210.AgentOAuthRequest>,
          _is.getType<_iufeehk4.AgentView>,
          _is.getType<_i09068cv.AgentViewDocument>,
          _is.getType<_iqje9mi5.AuditAction>,
          _is.getType<_ijhj7cd7.AuditEvent>,
          _is.getType<_i2sn5a56.AuditSubject>,
          _is.getType<_iq2w1sa5.Entitlement>,
          _is.getType<_ipnf4x0i.EntitlementSource>,
          _is.getType<_imqwzx9j.EntitlementStatus>,
          _is.getType<_iw7l0hzr.SolanaBillingChallenge>,
          _is.getType<_iwxkomal.SolanaPlanView>,
          _is.getType<_in1nt6tx.StripeCustomer>,
          _is.getType<_iouaddet.AllocationInput>,
          _is.getType<_ixyov90t.BudgetMonthSummary>,
          _is.getType<_ihanl5km.BudgetMonthView>,
          _is.getType<_ii8h2sft.EnvelopeMonthView>,
          _is.getType<_i01fne9j.BudgetTemplate>,
          _is.getType<_iagnrffn.BudgetTemplateLine>,
          _is.getType<_iwxpkdmg.Category>,
          _is.getType<_i4zfq652.Confidence>,
          _is.getType<_iynfhhr3.SyncStatus>,
          _is.getType<_ifkkj8i4.DataImport>,
          _is.getType<_ioc0mxum.DataImportAccountView>,
          _is.getType<_ilr4dxr8.DataImportBlob>,
          _is.getType<_ivweouxc.DataImportLink>,
          _is.getType<_iwmwzzqo.DataImportNote>,
          _is.getType<_iyla2pog.DataImportProgress>,
          _is.getType<_in514vlh.DataImportSource>,
          _is.getType<_i7poheen.DataImportStatus>,
          _is.getType<_iilszce7.DataImportSummary>,
          _is.getType<_i0pgdgto.YnabPlanChoice>,
          _is.getType<_i8zowsb0.YnabPlanList>,
          _is.getType<_i03vgs6n.ChangeScope>,
          _is.getType<_iamyw1yn.Entity>,
          _is.getType<_is12mxpv.EntityChangedEvent>,
          _is.getType<_ihqn2h4c.EntitySummaryView>,
          _is.getType<_ifl4yivq.EnvelopeGoal>,
          _is.getType<_i61aeoqs.EnvelopeGoalKind>,
          _is.getType<_ikt21dfw.Envelope>,
          _is.getType<_iozei2bz.AgentAllowanceExhaustedException>,
          _is.getType<_iurccglg.AgentProviderException>,
          _is.getType<_i6p28blo.AgentProviderUnavailableException>,
          _is.getType<_io2kod1y.AuthenticationRequiredException>,
          _is.getType<_i9zkhl6f.BillingProviderException>,
          _is.getType<_i5kq7itn.BillingRailUnavailableException>,
          _is.getType<_ik3lny6q.EntitlementRequiredException>,
          _is.getType<_iha6yc5u.ForbiddenException>,
          _is.getType<_if5umnl3.FxRateUnavailableException>,
          _is.getType<_i2i3p91c.JournalDraftChangedException>,
          _is.getType<_izob2ctl.NotFoundException>,
          _is.getType<_i4yu9vcq.TaxRulesUnavailableException>,
          _is.getType<_igpdbyom.ValidationException>,
          _is.getType<_i4nmh6wd.WalletPreviewRateLimitedException>,
          _is.getType<_iuflqeka.FxBackfillFutureCallFetchModel>,
          _is.getType<_i8cxakqz.FxLatestSnapshot>,
          _is.getType<_ifsg8hc8.FxProvider>,
          _is.getType<_i8bj7347.FxQuoteView>,
          _is.getType<_i46rvf1t.FxRate>,
          _is.getType<_i15udi7x.FxRateQuote>,
          _is.getType<_idawswl5.GoalAdjustmentView>,
          _is.getType<_ilbew294.GoalIllustrationView>,
          _is.getType<_iyudl84j.GoalInputView>,
          _is.getType<_iwzo9jpi.GoalPlanRequest>,
          _is.getType<_ijwnnn4s.GoalPlanView>,
          _is.getType<_iekkgp9q.GoalSourceView>,
          _is.getType<_ikln8egz.GoalStartView>,
          _is.getType<_ifxkkcvq.GoalSuggestionView>,
          _is.getType<_in12f4ex.GoalTemplateView>,
          _is.getType<_ii4xxxef.IncomeIdeaView>,
          _is.getType<_iinxg4w7.IncomeIdeasView>,
          _is.getType<_i629rbc4.LifeGoal>,
          _is.getType<_igjfd3zu.LifeGoalKind>,
          _is.getType<_i2pfdkbh.LifeGoalView>,
          _is.getType<_i2mb1wlt.PayBenchmarkView>,
          _is.getType<_i1zxd9tk.SpendingQuestionView>,
          _is.getType<_ij92xyhg.BigCostOutcomeView>,
          _is.getType<_idiirwo5.ImagineChangeKind>,
          _is.getType<_ib3d4r3h.ImagineChoiceView>,
          _is.getType<_iuz810ds.ImagineIdeaView>,
          _is.getType<_ihuj3vhi.ImagineInputView>,
          _is.getType<_i09en1d1.ImagineRequest>,
          _is.getType<_iyhanjym.ImagineSourceView>,
          _is.getType<_i4xkrujn.ImagineStartView>,
          _is.getType<_i8mm9rke.ImagineWorkKind>,
          _is.getType<_il7d0tzo.ImaginedBudgetLineView>,
          _is.getType<_izov5ds2.ImaginedChangeInput>,
          _is.getType<_i4nrenbm.ImaginedFutureView>,
          _is.getType<_iq8v6nbp.ImaginedScenario>,
          _is.getType<_ieh0yveh.ImaginedYearView>,
          _is.getType<_ird5tc3p.TakeHomeLineView>,
          _is.getType<_ivnlubr4.TakeHomeView>,
          _is.getType<_ikgmcjq7.Institution>,
          _is.getType<_iclizrec.InstitutionLocation>,
          _is.getType<_irktx9wy.Contact>,
          _is.getType<_ieo52hxk.ContactInput>,
          _is.getType<_i90qtcko.ExpectedInvoiceIncomeView>,
          _is.getType<_ito1mt8v.Invoice>,
          _is.getType<_iboc36sz.InvoiceCurrencyTotalView>,
          _is.getType<_icczakah.InvoiceDelivery>,
          _is.getType<_iuovx7io.InvoiceDeliveryKind>,
          _is.getType<_ifje9e7g.InvoiceDisplayState>,
          _is.getType<_ifpoms2i.InvoiceDraftInput>,
          _is.getType<_ip0bsqst.InvoiceLine>,
          _is.getType<_i0iogayq.InvoiceLineInput>,
          _is.getType<_iiutgdz3.InvoiceLineTaxKind>,
          _is.getType<_ihl8cxh6.InvoiceListItem>,
          _is.getType<_izc8j32w.InvoiceListView>,
          _is.getType<_inch4yaj.InvoicePayment>,
          _is.getType<_iuf7ady8.InvoiceProfile>,
          _is.getType<_i4ohtbm3.InvoiceProfileInput>,
          _is.getType<_ieagfwzz.InvoiceProfileView>,
          _is.getType<_iis47blz.InvoiceSource>,
          _is.getType<_it9d6hm1.InvoiceStatus>,
          _is.getType<_ixlwp6px.InvoiceTaxRoundingMethod>,
          _is.getType<_isoresp1.InvoiceTaxSummaryView>,
          _is.getType<_ijzylexe.InvoiceView>,
          _is.getType<_iqqjzj2w.Journal>,
          _is.getType<_ir2x9nup.JournalDraftConfirmation>,
          _is.getType<_i6l0fo54.JournalLine>,
          _is.getType<_id7zp91q.JournalLineInput>,
          _is.getType<_ivazbnnp.LedgerAccount>,
          _is.getType<_i7t4btg4.LedgerPeriodLock>,
          _is.getType<_i5gsx3ds.TrialBalanceRowView>,
          _is.getType<_i7q128aw.TrialBalanceView>,
          _is.getType<_it063edt.EntityInvite>,
          _is.getType<_i8sv94iu.EntityInviteCreated>,
          _is.getType<_irsb8bau.EntityInvitePreview>,
          _is.getType<_i4ixpnmw.EntityInviteView>,
          _is.getType<_i13bpocy.EntityMember>,
          _is.getType<_iiz42416.EntityMemberView>,
          _is.getType<_iu532oub.EntityRole>,
          _is.getType<_igdgld5u.MonthlyAllocation>,
          _is.getType<_itjvsy9x.FineReviewCurrencyView>,
          _is.getType<_iyx840oh.FineReviewLineView>,
          _is.getType<_imxwk3jt.FineReviewView>,
          _is.getType<_is7ha23q.Notice>,
          _is.getType<_i96lg6oj.NoticeDraft>,
          _is.getType<_ignezpci.Payee>,
          _is.getType<_i1vmvtrm.PlaidConnection>,
          _is.getType<_ikix5u8n.PrivateAiStatus>,
          _is.getType<_i1bis6rt.PrivateGuide>,
          _is.getType<_izdveuq1.ProjectDraft>,
          _is.getType<_iihbx3e0.PurchaseDecision>,
          _is.getType<_is2plg7u.PurchaseReference>,
          _is.getType<_i4nn7aei.CarFinanceType>,
          _is.getType<_izfz06qu.CarOptionInput>,
          _is.getType<_icz5q7ga.CarOptionView>,
          _is.getType<_i5ydv691.CarPlanRequest>,
          _is.getType<_il3cvcn4.CarPlanView>,
          _is.getType<_ixabveh2.EquityPointView>,
          _is.getType<_i979ko1h.GrowthCaseView>,
          _is.getType<_ioqywhyt.HomeBuyerType>,
          _is.getType<_i78n6aiq.HomePlanRequest>,
          _is.getType<_ij05ws5f.HomePlanView>,
          _is.getType<_i8gtg4qz.HousePriceTrendView>,
          _is.getType<_iwqk2tdt.LifePreference>,
          _is.getType<_i5peq1ex.LifePreferenceTopic>,
          _is.getType<_iz099vkq.MortgageRepayment>,
          _is.getType<_imjs2tlg.PlanCheckView>,
          _is.getType<_icofyg6a.PlanCutView>,
          _is.getType<_i5ormlco.PlanMonthView>,
          _is.getType<_iyfyb9wr.PlanSourceView>,
          _is.getType<_i30oj5nz.PurchaseReasonInput>,
          _is.getType<_ii8b7mab.PurchaseWhatIfView>,
          _is.getType<_iejetk6y.RentBuyPointView>,
          _is.getType<_itj5zk3r.WeighedReasonView>,
          _is.getType<_ip5o2cwz.DocumentLink>,
          _is.getType<_iuncjqc9.DocumentLinkView>,
          _is.getType<_ircl2kf6.DocumentReading>,
          _is.getType<_inylos9v.DocumentSuggestion>,
          _is.getType<_i040jp58.InboxReceipt>,
          _is.getType<_it5m4ofp.ReceiptAttachment>,
          _is.getType<_iuhpjei8.ReceiptReview>,
          _is.getType<_iumxv1y0.ReceiptSuggestions>,
          _is.getType<_ifyspefa.ReceiptSummary>,
          _is.getType<_ibo9yrww.ReceiptUpload>,
          _is.getType<_i9is7zb8.RecurringTransaction>,
          _is.getType<_i9t71w04.CryptoBreakdownGrouping>,
          _is.getType<_id3mj5jh.CryptoBreakdownRow>,
          _is.getType<_ivz6et46.CryptoBreakdownView>,
          _is.getType<_ieg4kkwo.NetWorthAccountRow>,
          _is.getType<_if6ke1e2.NetWorthCurrencyRow>,
          _is.getType<_i2p47r1m.NetWorthEntityRow>,
          _is.getType<_iiyi1fdi.NetWorthGranularity>,
          _is.getType<_izpykydm.NetWorthHistoryView>,
          _is.getType<_ihwosu5p.NetWorthPoint>,
          _is.getType<_idk5va87.NetWorthView>,
          _is.getType<_ijpgwwdu.ReportGrouping>,
          _is.getType<_ikppksh7.SpendingRow>,
          _is.getType<_i99f9doz.UserSettings>,
          _is.getType<_ic4zfx3b.TaxBandSliceView>,
          _is.getType<_iv5oayw3.TaxCategoryView>,
          _is.getType<_i63eatye.TaxDeadlineView>,
          _is.getType<_ixm9q9lk.TaxFigureView>,
          _is.getType<_ivss6b81.TaxLiabilityView>,
          _is.getType<_iuft4v7q.TaxOpportunityView>,
          _is.getType<_i20z9jax.TaxProfileRecord>,
          _is.getType<_i6llsezf.TaxReportLineView>,
          _is.getType<_inb54q20.TaxReportView>,
          _is.getType<_i97pej5a.TaxRuleCaveatView>,
          _is.getType<_ilbx4erh.TaxSummaryCategoryTotalView>,
          _is.getType<_iok5qj2e.TaxSummaryFxNoteView>,
          _is.getType<_it9yyajv.TaxSummarySalesTaxQuarterView>,
          _is.getType<_iabhnw50.TaxSummarySalesTaxRateView>,
          _is.getType<_i5jsilqj.TaxSummaryView>,
          _is.getType<_ij9k0z9z.TaxSummaryWalletView>,
          _is.getType<_i6dj6ji0.TransactionRule>,
          _is.getType<_ibzcfs2k.ImportResult>,
          _is.getType<_isp6bezg.ImportRow>,
          _is.getType<_igokbqfh.ReconcileResult>,
          _is.getType<_iqhl4hru.Transaction>,
          _is.getType<_i4fvctax.TransactionFlag>,
          _is.getType<_ipd1rac6.TransactionInput>,
          _is.getType<_ioneruif.TransactionKind>,
          _is.getType<_ipio7ws3.TransactionLine>,
          _is.getType<_imsv7m6w.TransactionLineInput>,
          _is.getType<_i7f3q91r.TransactionPage>,
          _is.getType<_ioinkgwn.TransactionQuery>,
          _is.getType<_i3rynkdl.TransactionStatus>,
          _is.getType<_ilixdhed.TransactionView>,
          _is.getType<_ign516jt.Transfer>,
          _is.getType<_iah0rmrk.TransferInput>,
          _is.getType<_i3n9n3ej.TransferPeerView>,
          _is.getType<_iw6q2afx.AssetPrice>,
          _is.getType<_iq0sbxsc.HoldingPosition>,
          _is.getType<_i6j30n20.PriceQuality>,
          _is.getType<_iu1a5mev.PriceSource>,
          _is.getType<_i4uehszw.SpamVerdict>,
          _is.getType<_ilu5i0rn.Wallet>,
          _is.getType<_iqqppnaa.WalletHolding>,
          _is.getType<_i73xhbar.WalletNetworkState>,
          _is.getType<_iuw2colh.WalletPreview>,
          _is.getType<_icbqx9y3.WalletPreviewNetwork>,
          _is.getType<_iq3dotek.WalletPreviewRateWindow>,
          _is.getType<_ipdq2p58.WalletSyncResult>,
          _is.getType<_ivsmsmw6.WalletTaxYearSummary>,
          _is.getType<_i6m1jx15.WalletTransaction>,
          _is.getType<_iz2jf14v.Account?>,
          _is.getType<_i53yl4yp.AccountBalancesView?>,
          _is.getType<_i87oqvv1.AccountValuation?>,
          _is.getType<_ig9cy6ku.ValuationSource?>,
          _is.getType<_i8g2gx4m.AgentCitation?>,
          _is.getType<_isfmgqgu.AgentConversation?>,
          _is.getType<_i769eo9u.AgentEvent?>,
          _is.getType<_iyhb15ax.AgentEventKind?>,
          _is.getType<_inwxyid7.AgentMessage?>,
          _is.getType<_iy2njbiw.AgentMessageRole?>,
          _is.getType<_iqh65hzq.AgentProposal?>,
          _is.getType<_idxyy01n.AgentProposalKind?>,
          _is.getType<_iksk16ej.AgentProposalStatus?>,
          _is.getType<_ic667156.AgentProvider?>,
          _is.getType<_ipqgbdtd.AgentProviderSettings?>,
          _is.getType<_i0760q1h.AgentProviderSettingsView?>,
          _is.getType<_i4sa9v23.AgentUsagePurpose?>,
          _is.getType<_igo4k2bu.AgentUsageRecord?>,
          _is.getType<_ivok33cy.AgentUsageReservation?>,
          _is.getType<_iw3znqik.AgentUsageReservationState?>,
          _is.getType<_ipqjijih.AgentUsageView?>,
          _is.getType<_i8betnj7.AgentAccessToken?>,
          _is.getType<_iis6jewo.AgentAccessTokenCreated?>,
          _is.getType<_i4mcrc97.AgentAccessTokenView?>,
          _is.getType<_ijwp5oh1.AgentAccessLevel?>,
          _is.getType<_iv8rgh56.AgentConnectionView?>,
          _is.getType<_iqz7b7iz.AgentOAuthClient?>,
          _is.getType<_iuu4nkml.AgentOAuthConsentView?>,
          _is.getType<_ij3qsi27.AgentOAuthDecision?>,
          _is.getType<_ics6i9qq.AgentOAuthGrant?>,
          _is.getType<_i0r4x05k.AgentOAuthRegistration?>,
          _is.getType<_ijin0210.AgentOAuthRequest?>,
          _is.getType<_iufeehk4.AgentView?>,
          _is.getType<_i09068cv.AgentViewDocument?>,
          _is.getType<_iqje9mi5.AuditAction?>,
          _is.getType<_ijhj7cd7.AuditEvent?>,
          _is.getType<_i2sn5a56.AuditSubject?>,
          _is.getType<_iq2w1sa5.Entitlement?>,
          _is.getType<_ipnf4x0i.EntitlementSource?>,
          _is.getType<_imqwzx9j.EntitlementStatus?>,
          _is.getType<_iw7l0hzr.SolanaBillingChallenge?>,
          _is.getType<_iwxkomal.SolanaPlanView?>,
          _is.getType<_in1nt6tx.StripeCustomer?>,
          _is.getType<_iouaddet.AllocationInput?>,
          _is.getType<_ixyov90t.BudgetMonthSummary?>,
          _is.getType<_ihanl5km.BudgetMonthView?>,
          _is.getType<_ii8h2sft.EnvelopeMonthView?>,
          _is.getType<_i01fne9j.BudgetTemplate?>,
          _is.getType<_iagnrffn.BudgetTemplateLine?>,
          _is.getType<_iwxpkdmg.Category?>,
          _is.getType<_i4zfq652.Confidence?>,
          _is.getType<_iynfhhr3.SyncStatus?>,
          _is.getType<_ifkkj8i4.DataImport?>,
          _is.getType<_ioc0mxum.DataImportAccountView?>,
          _is.getType<_ilr4dxr8.DataImportBlob?>,
          _is.getType<_ivweouxc.DataImportLink?>,
          _is.getType<_iwmwzzqo.DataImportNote?>,
          _is.getType<_iyla2pog.DataImportProgress?>,
          _is.getType<_in514vlh.DataImportSource?>,
          _is.getType<_i7poheen.DataImportStatus?>,
          _is.getType<_iilszce7.DataImportSummary?>,
          _is.getType<_i0pgdgto.YnabPlanChoice?>,
          _is.getType<_i8zowsb0.YnabPlanList?>,
          _is.getType<_i03vgs6n.ChangeScope?>,
          _is.getType<_iamyw1yn.Entity?>,
          _is.getType<_is12mxpv.EntityChangedEvent?>,
          _is.getType<_ihqn2h4c.EntitySummaryView?>,
          _is.getType<_ifl4yivq.EnvelopeGoal?>,
          _is.getType<_i61aeoqs.EnvelopeGoalKind?>,
          _is.getType<_ikt21dfw.Envelope?>,
          _is.getType<_iozei2bz.AgentAllowanceExhaustedException?>,
          _is.getType<_iurccglg.AgentProviderException?>,
          _is.getType<_i6p28blo.AgentProviderUnavailableException?>,
          _is.getType<_io2kod1y.AuthenticationRequiredException?>,
          _is.getType<_i9zkhl6f.BillingProviderException?>,
          _is.getType<_i5kq7itn.BillingRailUnavailableException?>,
          _is.getType<_ik3lny6q.EntitlementRequiredException?>,
          _is.getType<_iha6yc5u.ForbiddenException?>,
          _is.getType<_if5umnl3.FxRateUnavailableException?>,
          _is.getType<_i2i3p91c.JournalDraftChangedException?>,
          _is.getType<_izob2ctl.NotFoundException?>,
          _is.getType<_i4yu9vcq.TaxRulesUnavailableException?>,
          _is.getType<_igpdbyom.ValidationException?>,
          _is.getType<_i4nmh6wd.WalletPreviewRateLimitedException?>,
          _is.getType<_iuflqeka.FxBackfillFutureCallFetchModel?>,
          _is.getType<_i8cxakqz.FxLatestSnapshot?>,
          _is.getType<_ifsg8hc8.FxProvider?>,
          _is.getType<_i8bj7347.FxQuoteView?>,
          _is.getType<_i46rvf1t.FxRate?>,
          _is.getType<_i15udi7x.FxRateQuote?>,
          _is.getType<_idawswl5.GoalAdjustmentView?>,
          _is.getType<_ilbew294.GoalIllustrationView?>,
          _is.getType<_iyudl84j.GoalInputView?>,
          _is.getType<_iwzo9jpi.GoalPlanRequest?>,
          _is.getType<_ijwnnn4s.GoalPlanView?>,
          _is.getType<_iekkgp9q.GoalSourceView?>,
          _is.getType<_ikln8egz.GoalStartView?>,
          _is.getType<_ifxkkcvq.GoalSuggestionView?>,
          _is.getType<_in12f4ex.GoalTemplateView?>,
          _is.getType<_ii4xxxef.IncomeIdeaView?>,
          _is.getType<_iinxg4w7.IncomeIdeasView?>,
          _is.getType<_i629rbc4.LifeGoal?>,
          _is.getType<_igjfd3zu.LifeGoalKind?>,
          _is.getType<_i2pfdkbh.LifeGoalView?>,
          _is.getType<_i2mb1wlt.PayBenchmarkView?>,
          _is.getType<_i1zxd9tk.SpendingQuestionView?>,
          _is.getType<_ij92xyhg.BigCostOutcomeView?>,
          _is.getType<_idiirwo5.ImagineChangeKind?>,
          _is.getType<_ib3d4r3h.ImagineChoiceView?>,
          _is.getType<_iuz810ds.ImagineIdeaView?>,
          _is.getType<_ihuj3vhi.ImagineInputView?>,
          _is.getType<_i09en1d1.ImagineRequest?>,
          _is.getType<_iyhanjym.ImagineSourceView?>,
          _is.getType<_i4xkrujn.ImagineStartView?>,
          _is.getType<_i8mm9rke.ImagineWorkKind?>,
          _is.getType<_il7d0tzo.ImaginedBudgetLineView?>,
          _is.getType<_izov5ds2.ImaginedChangeInput?>,
          _is.getType<_i4nrenbm.ImaginedFutureView?>,
          _is.getType<_iq8v6nbp.ImaginedScenario?>,
          _is.getType<_ieh0yveh.ImaginedYearView?>,
          _is.getType<_ird5tc3p.TakeHomeLineView?>,
          _is.getType<_ivnlubr4.TakeHomeView?>,
          _is.getType<_ikgmcjq7.Institution?>,
          _is.getType<_iclizrec.InstitutionLocation?>,
          _is.getType<_irktx9wy.Contact?>,
          _is.getType<_ieo52hxk.ContactInput?>,
          _is.getType<_i90qtcko.ExpectedInvoiceIncomeView?>,
          _is.getType<_ito1mt8v.Invoice?>,
          _is.getType<_iboc36sz.InvoiceCurrencyTotalView?>,
          _is.getType<_icczakah.InvoiceDelivery?>,
          _is.getType<_iuovx7io.InvoiceDeliveryKind?>,
          _is.getType<_ifje9e7g.InvoiceDisplayState?>,
          _is.getType<_ifpoms2i.InvoiceDraftInput?>,
          _is.getType<_ip0bsqst.InvoiceLine?>,
          _is.getType<_i0iogayq.InvoiceLineInput?>,
          _is.getType<_iiutgdz3.InvoiceLineTaxKind?>,
          _is.getType<_ihl8cxh6.InvoiceListItem?>,
          _is.getType<_izc8j32w.InvoiceListView?>,
          _is.getType<_inch4yaj.InvoicePayment?>,
          _is.getType<_iuf7ady8.InvoiceProfile?>,
          _is.getType<_i4ohtbm3.InvoiceProfileInput?>,
          _is.getType<_ieagfwzz.InvoiceProfileView?>,
          _is.getType<_iis47blz.InvoiceSource?>,
          _is.getType<_it9d6hm1.InvoiceStatus?>,
          _is.getType<_ixlwp6px.InvoiceTaxRoundingMethod?>,
          _is.getType<_isoresp1.InvoiceTaxSummaryView?>,
          _is.getType<_ijzylexe.InvoiceView?>,
          _is.getType<_iqqjzj2w.Journal?>,
          _is.getType<_ir2x9nup.JournalDraftConfirmation?>,
          _is.getType<_i6l0fo54.JournalLine?>,
          _is.getType<_id7zp91q.JournalLineInput?>,
          _is.getType<_ivazbnnp.LedgerAccount?>,
          _is.getType<_i7t4btg4.LedgerPeriodLock?>,
          _is.getType<_i5gsx3ds.TrialBalanceRowView?>,
          _is.getType<_i7q128aw.TrialBalanceView?>,
          _is.getType<_it063edt.EntityInvite?>,
          _is.getType<_i8sv94iu.EntityInviteCreated?>,
          _is.getType<_irsb8bau.EntityInvitePreview?>,
          _is.getType<_i4ixpnmw.EntityInviteView?>,
          _is.getType<_i13bpocy.EntityMember?>,
          _is.getType<_iiz42416.EntityMemberView?>,
          _is.getType<_iu532oub.EntityRole?>,
          _is.getType<_igdgld5u.MonthlyAllocation?>,
          _is.getType<_itjvsy9x.FineReviewCurrencyView?>,
          _is.getType<_iyx840oh.FineReviewLineView?>,
          _is.getType<_imxwk3jt.FineReviewView?>,
          _is.getType<_is7ha23q.Notice?>,
          _is.getType<_i96lg6oj.NoticeDraft?>,
          _is.getType<_ignezpci.Payee?>,
          _is.getType<_i1vmvtrm.PlaidConnection?>,
          _is.getType<_ikix5u8n.PrivateAiStatus?>,
          _is.getType<_i1bis6rt.PrivateGuide?>,
          _is.getType<_izdveuq1.ProjectDraft?>,
          _is.getType<_iihbx3e0.PurchaseDecision?>,
          _is.getType<_is2plg7u.PurchaseReference?>,
          _is.getType<_i4nn7aei.CarFinanceType?>,
          _is.getType<_izfz06qu.CarOptionInput?>,
          _is.getType<_icz5q7ga.CarOptionView?>,
          _is.getType<_i5ydv691.CarPlanRequest?>,
          _is.getType<_il3cvcn4.CarPlanView?>,
          _is.getType<_ixabveh2.EquityPointView?>,
          _is.getType<_i979ko1h.GrowthCaseView?>,
          _is.getType<_ioqywhyt.HomeBuyerType?>,
          _is.getType<_i78n6aiq.HomePlanRequest?>,
          _is.getType<_ij05ws5f.HomePlanView?>,
          _is.getType<_i8gtg4qz.HousePriceTrendView?>,
          _is.getType<_iwqk2tdt.LifePreference?>,
          _is.getType<_i5peq1ex.LifePreferenceTopic?>,
          _is.getType<_iz099vkq.MortgageRepayment?>,
          _is.getType<_imjs2tlg.PlanCheckView?>,
          _is.getType<_icofyg6a.PlanCutView?>,
          _is.getType<_i5ormlco.PlanMonthView?>,
          _is.getType<_iyfyb9wr.PlanSourceView?>,
          _is.getType<_i30oj5nz.PurchaseReasonInput?>,
          _is.getType<_ii8b7mab.PurchaseWhatIfView?>,
          _is.getType<_iejetk6y.RentBuyPointView?>,
          _is.getType<_itj5zk3r.WeighedReasonView?>,
          _is.getType<_ip5o2cwz.DocumentLink?>,
          _is.getType<_iuncjqc9.DocumentLinkView?>,
          _is.getType<_ircl2kf6.DocumentReading?>,
          _is.getType<_inylos9v.DocumentSuggestion?>,
          _is.getType<_i040jp58.InboxReceipt?>,
          _is.getType<_it5m4ofp.ReceiptAttachment?>,
          _is.getType<_iuhpjei8.ReceiptReview?>,
          _is.getType<_iumxv1y0.ReceiptSuggestions?>,
          _is.getType<_ifyspefa.ReceiptSummary?>,
          _is.getType<_ibo9yrww.ReceiptUpload?>,
          _is.getType<_i9is7zb8.RecurringTransaction?>,
          _is.getType<_i9t71w04.CryptoBreakdownGrouping?>,
          _is.getType<_id3mj5jh.CryptoBreakdownRow?>,
          _is.getType<_ivz6et46.CryptoBreakdownView?>,
          _is.getType<_ieg4kkwo.NetWorthAccountRow?>,
          _is.getType<_if6ke1e2.NetWorthCurrencyRow?>,
          _is.getType<_i2p47r1m.NetWorthEntityRow?>,
          _is.getType<_iiyi1fdi.NetWorthGranularity?>,
          _is.getType<_izpykydm.NetWorthHistoryView?>,
          _is.getType<_ihwosu5p.NetWorthPoint?>,
          _is.getType<_idk5va87.NetWorthView?>,
          _is.getType<_ijpgwwdu.ReportGrouping?>,
          _is.getType<_ikppksh7.SpendingRow?>,
          _is.getType<_i99f9doz.UserSettings?>,
          _is.getType<_ic4zfx3b.TaxBandSliceView?>,
          _is.getType<_iv5oayw3.TaxCategoryView?>,
          _is.getType<_i63eatye.TaxDeadlineView?>,
          _is.getType<_ixm9q9lk.TaxFigureView?>,
          _is.getType<_ivss6b81.TaxLiabilityView?>,
          _is.getType<_iuft4v7q.TaxOpportunityView?>,
          _is.getType<_i20z9jax.TaxProfileRecord?>,
          _is.getType<_i6llsezf.TaxReportLineView?>,
          _is.getType<_inb54q20.TaxReportView?>,
          _is.getType<_i97pej5a.TaxRuleCaveatView?>,
          _is.getType<_ilbx4erh.TaxSummaryCategoryTotalView?>,
          _is.getType<_iok5qj2e.TaxSummaryFxNoteView?>,
          _is.getType<_it9yyajv.TaxSummarySalesTaxQuarterView?>,
          _is.getType<_iabhnw50.TaxSummarySalesTaxRateView?>,
          _is.getType<_i5jsilqj.TaxSummaryView?>,
          _is.getType<_ij9k0z9z.TaxSummaryWalletView?>,
          _is.getType<_i6dj6ji0.TransactionRule?>,
          _is.getType<_ibzcfs2k.ImportResult?>,
          _is.getType<_isp6bezg.ImportRow?>,
          _is.getType<_igokbqfh.ReconcileResult?>,
          _is.getType<_iqhl4hru.Transaction?>,
          _is.getType<_i4fvctax.TransactionFlag?>,
          _is.getType<_ipd1rac6.TransactionInput?>,
          _is.getType<_ioneruif.TransactionKind?>,
          _is.getType<_ipio7ws3.TransactionLine?>,
          _is.getType<_imsv7m6w.TransactionLineInput?>,
          _is.getType<_i7f3q91r.TransactionPage?>,
          _is.getType<_ioinkgwn.TransactionQuery?>,
          _is.getType<_i3rynkdl.TransactionStatus?>,
          _is.getType<_ilixdhed.TransactionView?>,
          _is.getType<_ign516jt.Transfer?>,
          _is.getType<_iah0rmrk.TransferInput?>,
          _is.getType<_i3n9n3ej.TransferPeerView?>,
          _is.getType<_iw6q2afx.AssetPrice?>,
          _is.getType<_iq0sbxsc.HoldingPosition?>,
          _is.getType<_i6j30n20.PriceQuality?>,
          _is.getType<_iu1a5mev.PriceSource?>,
          _is.getType<_i4uehszw.SpamVerdict?>,
          _is.getType<_ilu5i0rn.Wallet?>,
          _is.getType<_iqqppnaa.WalletHolding?>,
          _is.getType<_i73xhbar.WalletNetworkState?>,
          _is.getType<_iuw2colh.WalletPreview?>,
          _is.getType<_icbqx9y3.WalletPreviewNetwork?>,
          _is.getType<_iq3dotek.WalletPreviewRateWindow?>,
          _is.getType<_ipdq2p58.WalletSyncResult?>,
          _is.getType<_ivsmsmw6.WalletTaxYearSummary?>,
          _is.getType<_i6m1jx15.WalletTransaction?>,
          _is.getType<List<_i8g2gx4m.AgentCitation>>,
          _is.getType<List<_i8g2gx4m.AgentCitation>?>,
          _is.getType<List<String>>,
          _is.getType<List<_iwxpkdmg.Category>>,
          _is.getType<List<_ii8h2sft.EnvelopeMonthView>>,
          _is.getType<List<_ioc0mxum.DataImportAccountView>>,
          _is.getType<List<_iwmwzzqo.DataImportNote>>,
          _is.getType<List<_i0pgdgto.YnabPlanChoice>>,
          _is.getType<List<_i15udi7x.FxRateQuote>>,
          _is.getType<Map<String, int>>,
          _is.getType<List<_idawswl5.GoalAdjustmentView>>,
          _is.getType<List<_ilbew294.GoalIllustrationView>>,
          _is.getType<List<_i1zxd9tk.SpendingQuestionView>>,
          _is.getType<List<_iekkgp9q.GoalSourceView>>,
          _is.getType<List<_in12f4ex.GoalTemplateView>>,
          _is.getType<List<_ifxkkcvq.GoalSuggestionView>>,
          _is.getType<List<_iyudl84j.GoalInputView>>,
          _is.getType<List<_ii4xxxef.IncomeIdeaView>>,
          _is.getType<List<_i2mb1wlt.PayBenchmarkView>>,
          _is.getType<List<_ihuj3vhi.ImagineInputView>>,
          _is.getType<List<_ib3d4r3h.ImagineChoiceView>>,
          _is.getType<List<_izov5ds2.ImaginedChangeInput>>,
          _is.getType<List<_iuz810ds.ImagineIdeaView>>,
          _is.getType<List<_iyhanjym.ImagineSourceView>>,
          _is.getType<List<_il7d0tzo.ImaginedBudgetLineView>>,
          _is.getType<List<_ieh0yveh.ImaginedYearView>>,
          _is.getType<List<_ij92xyhg.BigCostOutcomeView>>,
          _is.getType<List<_ird5tc3p.TakeHomeLineView>>,
          _is.getType<List<_i0iogayq.InvoiceLineInput>>,
          _is.getType<List<_ihl8cxh6.InvoiceListItem>>,
          _is.getType<List<_iboc36sz.InvoiceCurrencyTotalView>>,
          _is.getType<List<_ip0bsqst.InvoiceLine>>,
          _is.getType<List<_inch4yaj.InvoicePayment>>,
          _is.getType<List<_icczakah.InvoiceDelivery>>,
          _is.getType<List<_isoresp1.InvoiceTaxSummaryView>>,
          _is.getType<List<String>?>,
          _is.getType<List<_id7zp91q.JournalLineInput>>,
          _is.getType<List<_i5gsx3ds.TrialBalanceRowView>>,
          _is.getType<List<_iyx840oh.FineReviewLineView>>,
          _is.getType<List<_itjvsy9x.FineReviewCurrencyView>>,
          _is.getType<List<_ifz8weqz.NoticeStage>>,
          _is.getType<List<_ifz8weqz.NoticeDeadline>>,
          _is.getType<List<int>>,
          _is.getType<List<_izfz06qu.CarOptionInput>>,
          _is.getType<List<_i30oj5nz.PurchaseReasonInput>>,
          _is.getType<List<_i30oj5nz.PurchaseReasonInput>?>,
          _is.getType<List<_is.UuidValue>>,
          _is.getType<List<_is.UuidValue>?>,
          _is.getType<List<_icz5q7ga.CarOptionView>>,
          _is.getType<List<_itj5zk3r.WeighedReasonView>>,
          _is.getType<List<_iyfyb9wr.PlanSourceView>>,
          _is.getType<List<_ixabveh2.EquityPointView>>,
          _is.getType<List<_imjs2tlg.PlanCheckView>>,
          _is.getType<List<_i979ko1h.GrowthCaseView>>,
          _is.getType<List<_iejetk6y.RentBuyPointView>>,
          _is.getType<List<_i5ormlco.PlanMonthView>>,
          _is.getType<List<_icofyg6a.PlanCutView>>,
          _is.getType<List<_inylos9v.DocumentSuggestion>>,
          _is.getType<List<_ifz8weqz.WalletNetwork>>,
          _is.getType<List<_id3mj5jh.CryptoBreakdownRow>>,
          _is.getType<List<_ihwosu5p.NetWorthPoint>>,
          _is.getType<List<_if6ke1e2.NetWorthCurrencyRow>>,
          _is.getType<List<_i2p47r1m.NetWorthEntityRow>>,
          _is.getType<List<_ieg4kkwo.NetWorthAccountRow>>,
          _is.getType<List<_ic4zfx3b.TaxBandSliceView>>,
          _is.getType<List<_i6llsezf.TaxReportLineView>>,
          _is.getType<List<_ivss6b81.TaxLiabilityView>>,
          _is.getType<List<_i97pej5a.TaxRuleCaveatView>>,
          _is.getType<List<_ixm9q9lk.TaxFigureView>>,
          _is.getType<Map<String, String>>,
          _is.getType<List<_iuft4v7q.TaxOpportunityView>>,
          _is.getType<List<_ilbx4erh.TaxSummaryCategoryTotalView>>,
          _is.getType<List<_iabhnw50.TaxSummarySalesTaxRateView>>,
          _is.getType<List<_it9yyajv.TaxSummarySalesTaxQuarterView>>,
          _is.getType<List<_ij9k0z9z.TaxSummaryWalletView>>,
          _is.getType<List<_iok5qj2e.TaxSummaryFxNoteView>>,
          _is.getType<List<_imsv7m6w.TransactionLineInput>>,
          _is.getType<List<_ilixdhed.TransactionView>>,
          _is.getType<List<_ipio7ws3.TransactionLine>>,
          _is.getType<List<_ifz8weqz.WalletNetwork>?>,
          _is.getType<List<_icbqx9y3.WalletPreviewNetwork>>,
          _is.getType<List<_i3fh9aci.Account>>,
          _is.getType<List<_is.UuidValue>>,
          _is.getType<List<_itqzh2rv.AccountValuation>>,
          _is.getType<List<_ihq3j0fx.AgentConversation>>,
          _is.getType<List<_ixbh63dx.AgentMessage>>,
          _is.getType<List<_iqa5uoc4.AgentProposal>>,
          _is.getType<List<_i8fy0qox.AgentAccessTokenView>>,
          _is.getType<List<_i4bsd5ox.AgentConnectionView>>,
          _is.getType<List<_inwbkajl.AllocationInput>>,
          _is.getType<List<_ihbdj8p6.BudgetTemplate>>,
          _is.getType<List<_iz4ekkcc.BudgetTemplateLine>>,
          _is.getType<List<_iwlneq7u.Category>>,
          _is.getType<List<_ijr5552g.DataImport>>,
          _is.getType<List<_if2ry2np.Entity>>,
          _is.getType<List<_im3neacv.EntitySummaryView>>,
          _is.getType<List<_iuyjld9f.EnvelopeGoal>>,
          _is.getType<List<_igwnqatb.Envelope>>,
          _is.getType<List<_il4qra11.LifeGoalView>>,
          _is.getType<List<_id1312js.ImaginedScenario>>,
          _is.getType<List<_izagyfe8.Institution>>,
          _is.getType<List<_ikhzwrbf.Contact>>,
          _is.getType<List<_ifao5zfc.ExpectedInvoiceIncomeView>>,
          _is.getType<List<_iab1c098.LedgerAccount>>,
          _is.getType<List<_in0sxdux.JournalLineInput>>,
          _is.getType<List<_ixvlhhyv.Journal>>,
          _is.getType<List<_icjh3b69.JournalLine>>,
          _is.getType<List<_ictk02ka.AuditEvent>>,
          _is.getType<List<_imay763y.EntityMemberView>>,
          _is.getType<List<_iaw2v62h.EntityInviteView>>,
          _is.getType<List<_ild31pb0.Notice>>,
          _is.getType<List<_i2xhh3nq.Payee>>,
          _is.getType<List<_iyqk0wcc.PlaidConnection>>,
          _is.getType<List<_iuwummlr.LifePreference>>,
          _is.getType<List<_i3sluuic.DocumentLinkView>>,
          _is.getType<List<_ipwwe7l2.InboxReceipt>>,
          _is.getType<List<_izp0nooj.ReceiptSummary>>,
          _is.getType<List<_i6lbncsb.RecurringTransaction>>,
          _is.getType<List<_is.UuidValue>?>,
          _is.getType<List<_ijvd4zl8.SpendingRow>>,
          _is.getType<List<_ipz3w5am.BudgetMonthSummary>>,
          _is.getType<List<_i687t6y5.TaxCategoryView>>,
          _is.getType<List<_i5r4fio6.TaxDeadlineView>>,
          _is.getType<List<_i4wqhpw2.TransactionRule>>,
          _is.getType<List<_iw07wj0h.TransactionView>>,
          _is.getType<List<_iyod81ld.ImportRow>>,
          _is.getType<List<_ifz8weqz.WalletNetwork>>,
          _is.getType<List<_ifz8weqz.WalletNetwork>?>,
          _is.getType<List<_inqpauom.WalletNetworkState>>,
          _is.getType<List<_igcr1vxe.Wallet>>,
          _is.getType<List<_icu5m6lt.WalletHolding>>,
          _is.getType<List<_imzwq91q.WalletTransaction>>,
          _is.getType<List<_ilgsya0a.WalletTaxYearSummary>>,
          _is.getType<List<String>>,
          _is.getType<List<String>?>,
        ],
        modules: const [
          _iais.Protocol.new,
          _iacs.Protocol.new,
          _ifz8weqz.Protocol.new,
          _isp.Protocol.new,
        ],
        classNames: const [
          'Account',
          'AccountBalancesView',
          'AccountValuation',
          'ValuationSource',
          'AgentCitation',
          'AgentConversation',
          'AgentEvent',
          'AgentEventKind',
          'AgentMessage',
          'AgentMessageRole',
          'AgentProposal',
          'AgentProposalKind',
          'AgentProposalStatus',
          'AgentProvider',
          'AgentProviderSettings',
          'AgentProviderSettingsView',
          'AgentUsagePurpose',
          'AgentUsageRecord',
          'AgentUsageReservation',
          'AgentUsageReservationState',
          'AgentUsageView',
          'AgentAccessToken',
          'AgentAccessTokenCreated',
          'AgentAccessTokenView',
          'AgentAccessLevel',
          'AgentConnectionView',
          'AgentOAuthClient',
          'AgentOAuthConsentView',
          'AgentOAuthDecision',
          'AgentOAuthGrant',
          'AgentOAuthRegistration',
          'AgentOAuthRequest',
          'AgentView',
          'AgentViewDocument',
          'AuditAction',
          'AuditEvent',
          'AuditSubject',
          'Entitlement',
          'EntitlementSource',
          'EntitlementStatus',
          'SolanaBillingChallenge',
          'SolanaPlanView',
          'StripeCustomer',
          'AllocationInput',
          'BudgetMonthSummary',
          'BudgetMonthView',
          'EnvelopeMonthView',
          'BudgetTemplate',
          'BudgetTemplateLine',
          'Category',
          'Confidence',
          'SyncStatus',
          'DataImport',
          'DataImportAccountView',
          'DataImportBlob',
          'DataImportLink',
          'DataImportNote',
          'DataImportProgress',
          'DataImportSource',
          'DataImportStatus',
          'DataImportSummary',
          'YnabPlanChoice',
          'YnabPlanList',
          'ChangeScope',
          'Entity',
          'EntityChangedEvent',
          'EntitySummaryView',
          'EnvelopeGoal',
          'EnvelopeGoalKind',
          'Envelope',
          'AgentAllowanceExhaustedException',
          'AgentProviderException',
          'AgentProviderUnavailableException',
          'AuthenticationRequiredException',
          'BillingProviderException',
          'BillingRailUnavailableException',
          'EntitlementRequiredException',
          'ForbiddenException',
          'FxRateUnavailableException',
          'JournalDraftChangedException',
          'NotFoundException',
          'TaxRulesUnavailableException',
          'ValidationException',
          'WalletPreviewRateLimitedException',
          'FxBackfillFutureCallFetchModel',
          'FxLatestSnapshot',
          'FxProvider',
          'FxQuoteView',
          'FxRate',
          'FxRateQuote',
          'GoalAdjustmentView',
          'GoalIllustrationView',
          'GoalInputView',
          'GoalPlanRequest',
          'GoalPlanView',
          'GoalSourceView',
          'GoalStartView',
          'GoalSuggestionView',
          'GoalTemplateView',
          'IncomeIdeaView',
          'IncomeIdeasView',
          'LifeGoal',
          'LifeGoalKind',
          'LifeGoalView',
          'PayBenchmarkView',
          'SpendingQuestionView',
          'BigCostOutcomeView',
          'ImagineChangeKind',
          'ImagineChoiceView',
          'ImagineIdeaView',
          'ImagineInputView',
          'ImagineRequest',
          'ImagineSourceView',
          'ImagineStartView',
          'ImagineWorkKind',
          'ImaginedBudgetLineView',
          'ImaginedChangeInput',
          'ImaginedFutureView',
          'ImaginedScenario',
          'ImaginedYearView',
          'TakeHomeLineView',
          'TakeHomeView',
          'Institution',
          'InstitutionLocation',
          'Contact',
          'ContactInput',
          'ExpectedInvoiceIncomeView',
          'Invoice',
          'InvoiceCurrencyTotalView',
          'InvoiceDelivery',
          'InvoiceDeliveryKind',
          'InvoiceDisplayState',
          'InvoiceDraftInput',
          'InvoiceLine',
          'InvoiceLineInput',
          'InvoiceLineTaxKind',
          'InvoiceListItem',
          'InvoiceListView',
          'InvoicePayment',
          'InvoiceProfile',
          'InvoiceProfileInput',
          'InvoiceProfileView',
          'InvoiceSource',
          'InvoiceStatus',
          'InvoiceTaxRoundingMethod',
          'InvoiceTaxSummaryView',
          'InvoiceView',
          'Journal',
          'JournalDraftConfirmation',
          'JournalLine',
          'JournalLineInput',
          'LedgerAccount',
          'LedgerPeriodLock',
          'TrialBalanceRowView',
          'TrialBalanceView',
          'EntityInvite',
          'EntityInviteCreated',
          'EntityInvitePreview',
          'EntityInviteView',
          'EntityMember',
          'EntityMemberView',
          'EntityRole',
          'MonthlyAllocation',
          'FineReviewCurrencyView',
          'FineReviewLineView',
          'FineReviewView',
          'Notice',
          'NoticeDraft',
          'Payee',
          'PlaidConnection',
          'PrivateAiStatus',
          'PrivateGuide',
          'ProjectDraft',
          'PurchaseDecision',
          'PurchaseReference',
          'CarFinanceType',
          'CarOptionInput',
          'CarOptionView',
          'CarPlanRequest',
          'CarPlanView',
          'EquityPointView',
          'GrowthCaseView',
          'HomeBuyerType',
          'HomePlanRequest',
          'HomePlanView',
          'HousePriceTrendView',
          'LifePreference',
          'LifePreferenceTopic',
          'MortgageRepayment',
          'PlanCheckView',
          'PlanCutView',
          'PlanMonthView',
          'PlanSourceView',
          'PurchaseReasonInput',
          'PurchaseWhatIfView',
          'RentBuyPointView',
          'WeighedReasonView',
          'DocumentLink',
          'DocumentLinkView',
          'DocumentReading',
          'DocumentSuggestion',
          'InboxReceipt',
          'ReceiptAttachment',
          'ReceiptReview',
          'ReceiptSuggestions',
          'ReceiptSummary',
          'ReceiptUpload',
          'RecurringTransaction',
          'CryptoBreakdownGrouping',
          'CryptoBreakdownRow',
          'CryptoBreakdownView',
          'NetWorthAccountRow',
          'NetWorthCurrencyRow',
          'NetWorthEntityRow',
          'NetWorthGranularity',
          'NetWorthHistoryView',
          'NetWorthPoint',
          'NetWorthView',
          'ReportGrouping',
          'SpendingRow',
          'UserSettings',
          'TaxBandSliceView',
          'TaxCategoryView',
          'TaxDeadlineView',
          'TaxFigureView',
          'TaxLiabilityView',
          'TaxOpportunityView',
          'TaxProfileRecord',
          'TaxReportLineView',
          'TaxReportView',
          'TaxRuleCaveatView',
          'TaxSummaryCategoryTotalView',
          'TaxSummaryFxNoteView',
          'TaxSummarySalesTaxQuarterView',
          'TaxSummarySalesTaxRateView',
          'TaxSummaryView',
          'TaxSummaryWalletView',
          'TransactionRule',
          'ImportResult',
          'ImportRow',
          'ReconcileResult',
          'Transaction',
          'TransactionFlag',
          'TransactionInput',
          'TransactionKind',
          'TransactionLine',
          'TransactionLineInput',
          'TransactionPage',
          'TransactionQuery',
          'TransactionStatus',
          'TransactionView',
          'Transfer',
          'TransferInput',
          'TransferPeerView',
          'AssetPrice',
          'HoldingPosition',
          'PriceQuality',
          'PriceSource',
          'SpamVerdict',
          'Wallet',
          'WalletHolding',
          'WalletNetworkState',
          'WalletPreview',
          'WalletPreviewNetwork',
          'WalletPreviewRateWindow',
          'WalletSyncResult',
          'WalletTaxYearSummary',
          'WalletTransaction',
        ],
      );

  static List<_isp.TableDefinition> get targetTableDefinitions => [
    _isp.TableDefinition(
      name: 'account',
      dartName: 'Account',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'kind',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:AccountKind',
        ),
        _isp.ColumnDefinition(
          name: 'currencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'balanceSource',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:AccountBalanceSource',
        ),
        _isp.ColumnDefinition(
          name: 'balanceMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'onBudget',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'institutionId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'plaidConnectionId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'plaidAccountId',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'reportedBalanceMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'reportedBalanceAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'ledgerAccountId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'reconciledThroughDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'note',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'sortOrder',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'closedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'account_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'account_fk_1',
          columns: ['institutionId'],
          referenceTable: 'institution',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'account_fk_2',
          columns: ['plaidConnectionId'],
          referenceTable: 'plaid_connection',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'account_fk_3',
          columns: ['ledgerAccountId'],
          referenceTable: 'ledger_account',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.noAction,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'account_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'sortOrder',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'account_plaid_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'plaidConnectionId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'plaidAccountId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'account_ledger_account_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'ledgerAccountId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'account_valuation',
      dartName: 'AccountValuation',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'accountId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'valuationDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'valueMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'source',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:ValuationSource',
        ),
        _isp.ColumnDefinition(
          name: 'note',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'account_valuation_fk_0',
          columns: ['accountId'],
          referenceTable: 'account',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'account_valuation_account_date_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'accountId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'valuationDate',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'agent_access_token',
      dartName: 'AgentAccessToken',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'tokenHash',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'tokenPrefix',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'canPropose',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
        ),
        _isp.ColumnDefinition(
          name: 'canWrite',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'lastUsedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'revokedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_access_token_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'agent_access_token_hash_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'tokenHash',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_access_token_user_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'agent_conversation',
      dartName: 'AgentConversation',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'title',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_conversation_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_conversation_fk_1',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'agent_conversation_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'updatedAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_conversation_user_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'agent_message',
      dartName: 'AgentMessage',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'conversationId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'role',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:AgentMessageRole',
        ),
        _isp.ColumnDefinition(
          name: 'content',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'toolCallsJson',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'toolCallId',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'citationsJson',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'touchesTaxOrInvestment',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_message_fk_0',
          columns: ['conversationId'],
          referenceTable: 'agent_conversation',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'agent_message_conversation_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'conversationId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'agent_oauth_client',
      dartName: 'AgentOAuthClient',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'clientId',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'clientName',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'redirectUris',
          columnType: _isp.ColumnType.json,
          isNullable: false,
          dartType: 'List<String>',
        ),
        _isp.ColumnDefinition(
          name: 'registration',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:AgentOAuthRegistration',
        ),
        _isp.ColumnDefinition(
          name: 'clientUri',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'rotateRefreshTokens',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'true',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'fetchedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
      ],
      foreignKeys: [],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'agent_oauth_client_id_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'clientId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'agent_oauth_grant',
      dartName: 'AgentOAuthGrant',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'clientId',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'clientName',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'accessLevel',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:AgentAccessLevel',
        ),
        _isp.ColumnDefinition(
          name: 'resource',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'refreshTokenHash',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'refreshExpiresAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'lastUsedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'revokedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_oauth_grant_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'agent_oauth_grant_refresh_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'refreshTokenHash',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_oauth_grant_user_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'agent_oauth_request',
      dartName: 'AgentOAuthRequest',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'handle',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'clientId',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'redirectUri',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'state',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'codeChallenge',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'scope',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'resource',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'expiresAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'accessLevel',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'protocol:AgentAccessLevel?',
        ),
        _isp.ColumnDefinition(
          name: 'codeHash',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'codeExpiresAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'usedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'deniedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'grantId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
      ],
      foreignKeys: [],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'agent_oauth_request_handle_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'handle',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_oauth_request_code_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'codeHash',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_oauth_request_expiry_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'expiresAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'agent_proposal',
      dartName: 'AgentProposal',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'conversationId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'kind',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:AgentProposalKind',
        ),
        _isp.ColumnDefinition(
          name: 'payloadJson',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'summary',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'status',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:AgentProposalStatus',
          columnDefault: '\'pending\'',
        ),
        _isp.ColumnDefinition(
          name: 'rulesVersion',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'resolvedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_proposal_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_proposal_fk_1',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_proposal_fk_2',
          columns: ['conversationId'],
          referenceTable: 'agent_conversation',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'agent_proposal_entity_status_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'status',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_proposal_user_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'agent_provider_settings',
      dartName: 'AgentProviderSettings',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'baseUrl',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'model',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'encryptedApiKey',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'nonce',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'keyHint',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_provider_settings_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'agent_provider_settings_user_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'agent_usage_record',
      dartName: 'AgentUsageRecord',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'conversationId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'provider',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:AgentProvider',
        ),
        _isp.ColumnDefinition(
          name: 'model',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'promptTokens',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'cachedTokens',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'completionTokens',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'costMicroUsd',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'allowancePeriodStart',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'allowancePeriodEnd',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_usage_record_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_usage_record_fk_1',
          columns: ['conversationId'],
          referenceTable: 'agent_conversation',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'agent_usage_user_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_usage_conversation_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'conversationId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_usage_user_period_end_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'allowancePeriodEnd',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'agent_usage_reservation',
      dartName: 'AgentUsageReservation',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'attemptId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'purpose',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:AgentUsagePurpose',
        ),
        _isp.ColumnDefinition(
          name: 'periodStart',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'periodEnd',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'reservedMicroUsd',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'state',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:AgentUsageReservationState',
        ),
        _isp.ColumnDefinition(
          name: 'reservedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'expiresAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'usageRecordId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_usage_reservation_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_usage_reservation_fk_1',
          columns: ['usageRecordId'],
          referenceTable: 'agent_usage_record',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'agent_usage_reservation_attempt_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'attemptId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_usage_reservation_owner_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'state',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'expiresAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_usage_reservation_expiry_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'expiresAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_usage_reservation_record_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'usageRecordId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'agent_view',
      dartName: 'AgentView',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'title',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'source',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'dataJson',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'appName',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'expiresAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_view_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'agent_view_fk_1',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'agent_view_user_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'agent_view_expires_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'expiresAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'asset_price',
      dartName: 'AssetPrice',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'network',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:WalletNetwork',
        ),
        _isp.ColumnDefinition(
          name: 'assetId',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'symbol',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'currencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'unitPrice',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'source',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:PriceSource',
        ),
        _isp.ColumnDefinition(
          name: 'fetchedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'expiresAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
      ],
      foreignKeys: [],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'asset_price_network_asset_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'network',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'assetId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'asset_price_expires_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'expiresAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'audit_event',
      dartName: 'AuditEvent',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'actorId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'action',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:AuditAction',
        ),
        _isp.ColumnDefinition(
          name: 'subjectType',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'protocol:AuditSubject?',
        ),
        _isp.ColumnDefinition(
          name: 'subjectId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'payloadJson',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
          columnDefault: '\'{}\'',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'audit_event_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'audit_event_entity_created_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'budget_template',
      dartName: 'BudgetTemplate',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'budget_template_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'budget_template_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'budget_template_line',
      dartName: 'BudgetTemplateLine',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'templateId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'envelopeId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'allocatedMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'budget_template_line_fk_0',
          columns: ['templateId'],
          referenceTable: 'budget_template',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'budget_template_line_fk_1',
          columns: ['envelopeId'],
          referenceTable: 'envelope',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'budget_template_line_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'templateId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'envelopeId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'category',
      dartName: 'Category',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'sortOrder',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'isHidden',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'category_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'category_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'sortOrder',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'contact',
      dartName: 'Contact',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'email',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'phone',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'taxNumber',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'addressLines',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'city',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'region',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'postalCode',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'countryCode',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'isCustomer',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'true',
        ),
        _isp.ColumnDefinition(
          name: 'isSupplier',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'sourceId',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'archivedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'contact_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'contact_entity_name_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'name',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'contact_entity_source_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'sourceId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'data_import',
      dartName: 'DataImport',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'source',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:DataImportSource',
        ),
        _isp.ColumnDefinition(
          name: 'status',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:DataImportStatus',
        ),
        _isp.ColumnDefinition(
          name: 'fileNames',
          columnType: _isp.ColumnType.json,
          isNullable: false,
          dartType: 'List<String>',
        ),
        _isp.ColumnDefinition(
          name: 'summary',
          columnType: _isp.ColumnType.json,
          isNullable: true,
          dartType: 'protocol:DataImportSummary?',
        ),
        _isp.ColumnDefinition(
          name: 'progress',
          columnType: _isp.ColumnType.json,
          isNullable: true,
          dartType: 'protocol:DataImportProgress?',
        ),
        _isp.ColumnDefinition(
          name: 'error',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'appliedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'data_import_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'data_import_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'data_import_blob',
      dartName: 'DataImportBlob',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'dataImportId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'partIndex',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'content',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'data_import_blob_fk_0',
          columns: ['dataImportId'],
          referenceTable: 'data_import',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'data_import_blob_part_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'dataImportId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'name',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'partIndex',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'data_import_link',
      dartName: 'DataImportLink',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'scope',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'kind',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'sourceId',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'targetId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'dataImportId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'data_import_link_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'data_import_link_source_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'scope',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'kind',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'sourceId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'document_link',
      dartName: 'DocumentLink',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'documentId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'transactionId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'accountId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'suggested',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'document_link_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'document_link_fk_1',
          columns: ['documentId'],
          referenceTable: 'receipt_attachment',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'document_link_fk_2',
          columns: ['transactionId'],
          referenceTable: 'transaction',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'document_link_fk_3',
          columns: ['accountId'],
          referenceTable: 'account',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'document_link_document_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'documentId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'document_link_transaction_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'transactionId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'document_link_account_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'accountId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'entitlement',
      dartName: 'Entitlement',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'source',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:EntitlementSource',
        ),
        _isp.ColumnDefinition(
          name: 'externalId',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'status',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:EntitlementStatus',
        ),
        _isp.ColumnDefinition(
          name: 'planId',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'currentPeriodStart',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'currentPeriodEnd',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'entitlement_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'entitlement_rail_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'source',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'externalId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'entitlement_user_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'entity',
      dartName: 'Entity',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'ownerId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'kind',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:EntityKind',
        ),
        _isp.ColumnDefinition(
          name: 'countryCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'baseCurrencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'timeZone',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'accountingMode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:AccountingMode',
          columnDefault: '\'envelope\'',
        ),
        _isp.ColumnDefinition(
          name: 'fiscalYearEndMonth',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'fiscalYearEndDay',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'includeInNetWorth',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'true',
        ),
        _isp.ColumnDefinition(
          name: 'linkedPersonalEntityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'sortOrder',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'archivedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'entity_fk_0',
          columns: ['ownerId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.restrict,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'entity_fk_1',
          columns: ['linkedPersonalEntityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'entity_owner_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'ownerId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'sortOrder',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'entity_linked_personal_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'linkedPersonalEntityId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'entity_invite',
      dartName: 'EntityInvite',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'email',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'role',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:EntityRole',
        ),
        _isp.ColumnDefinition(
          name: 'tokenHash',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'invitedById',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'expiresAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'acceptedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'acceptedById',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'revokedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'entity_invite_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'entity_invite_fk_1',
          columns: ['invitedById'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'entity_invite_fk_2',
          columns: ['acceptedById'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'entity_invite_token_hash_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'tokenHash',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'entity_invite_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'entity_member',
      dartName: 'EntityMember',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'role',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:EntityRole',
        ),
        _isp.ColumnDefinition(
          name: 'invitedById',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'entity_member_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'entity_member_fk_1',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'entity_member_fk_2',
          columns: ['invitedById'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'entity_member_entity_user_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'entity_member_user_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'envelope',
      dartName: 'Envelope',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'categoryId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'sortOrder',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'note',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'taxCategoryCode',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'defaultLedgerAccountId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'isHidden',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'envelope_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'envelope_fk_1',
          columns: ['categoryId'],
          referenceTable: 'category',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.noAction,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'envelope_fk_2',
          columns: ['defaultLedgerAccountId'],
          referenceTable: 'ledger_account',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'envelope_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'envelope_category_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'categoryId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'sortOrder',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'envelope_goal',
      dartName: 'EnvelopeGoal',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'envelopeId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'kind',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:EnvelopeGoalKind',
        ),
        _isp.ColumnDefinition(
          name: 'amountMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'targetDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'envelope_goal_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'envelope_goal_fk_1',
          columns: ['envelopeId'],
          referenceTable: 'envelope',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'envelope_goal_envelope_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'envelopeId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'fx_rate',
      dartName: 'FxRate',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'rateDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'currencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'rate',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'provider',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:FxProvider',
        ),
        _isp.ColumnDefinition(
          name: 'fetchedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
      ],
      foreignKeys: [],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'fx_rate_currency_date_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'currencyCode',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'rateDate',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'fx_rate_date_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'rateDate',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'imagined_scenario',
      dartName: 'ImaginedScenario',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'title',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'ideaId',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'requestJson',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'takeHomeMonthlyMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'leftOverMonthlyMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'currencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'imagined_scenario_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'imagined_scenario_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'institution',
      dartName: 'Institution',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'slug',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'website',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'plaidInstitutionId',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'isDigitalBank',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'institution_slug_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'slug',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'institution_name_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'name',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'institution_location',
      dartName: 'InstitutionLocation',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'institutionId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'locationCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'isPopular',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'popularityRank',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'institution_location_fk_0',
          columns: ['institutionId'],
          referenceTable: 'institution',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'institution_location_institution_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'institutionId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'institution_location_code_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'locationCode',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'isPopular',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'popularityRank',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'institution_location_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'institutionId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'locationCode',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'invoice',
      dartName: 'Invoice',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'contactId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'status',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:InvoiceStatus',
          columnDefault: '\'draft\'',
        ),
        _isp.ColumnDefinition(
          name: 'number',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'reference',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'currencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'issueDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'supplyDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'dueDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'taxInclusive',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'taxRounding',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:InvoiceTaxRoundingMethod',
          columnDefault: '\'perLine\'',
        ),
        _isp.ColumnDefinition(
          name: 'taxRegistered',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'subtotalMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'taxMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'totalMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'paidMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'taxInTaxCurrencyMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'taxCurrencyRate',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'taxCurrencyRateDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'customerName',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'customerEmail',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'customerAddress',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'customerTaxNumber',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'notes',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'supplierName',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'supplierAddress',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'supplierTaxNumber',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'remindersEnabled',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'true',
        ),
        _isp.ColumnDefinition(
          name: 'remindersSent',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'lastReminderAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'publicToken',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'pdfPath',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'pdfSha256',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'source',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:InvoiceSource',
          columnDefault: '\'created\'',
        ),
        _isp.ColumnDefinition(
          name: 'sourceId',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'issuedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'firstSentAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'voidedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'voidReason',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'invoice_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'invoice_fk_1',
          columns: ['contactId'],
          referenceTable: 'contact',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'invoice_entity_status_due_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'status',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'dueDate',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'invoice_entity_number_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'number',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'invoice_public_token_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'publicToken',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'invoice_entity_source_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'sourceId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'invoice_contact_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'contactId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'invoice_delivery',
      dartName: 'InvoiceDelivery',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'invoiceId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'kind',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:InvoiceDeliveryKind',
        ),
        _isp.ColumnDefinition(
          name: 'toEmail',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'subject',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'succeeded',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
        ),
        _isp.ColumnDefinition(
          name: 'failure',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'pdfSha256',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'invoice_delivery_fk_0',
          columns: ['invoiceId'],
          referenceTable: 'invoice',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'invoice_delivery_invoice_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'invoiceId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'invoice_line',
      dartName: 'InvoiceLine',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'invoiceId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'position',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'description',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'quantityThousandths',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'unitPriceMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'discountBasisPoints',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'taxKind',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:InvoiceLineTaxKind',
          columnDefault: '\'standard\'',
        ),
        _isp.ColumnDefinition(
          name: 'taxRateBasisPoints',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'netMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'taxMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'grossMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'invoice_line_fk_0',
          columns: ['invoiceId'],
          referenceTable: 'invoice',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'invoice_line_invoice_position_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'invoiceId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'position',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'invoice_payment',
      dartName: 'InvoicePayment',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'invoiceId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'amountMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'paidOn',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'transactionId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'note',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'invoice_payment_fk_0',
          columns: ['invoiceId'],
          referenceTable: 'invoice',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'invoice_payment_fk_1',
          columns: ['transactionId'],
          referenceTable: 'transaction',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'invoice_payment_invoice_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'invoiceId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'invoice_payment_transaction_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'transactionId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'invoice_profile',
      dartName: 'InvoiceProfile',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'tradingName',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'legalName',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'address',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'email',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'phone',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'website',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'taxRegistered',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'taxNumber',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'companyNumber',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'paymentDetails',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'footer',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'accentColor',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
          columnDefault: '\'#0F766E\'',
        ),
        _isp.ColumnDefinition(
          name: 'logoPath',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'logoMimeType',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'logoToken',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'paymentTermsDays',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '30',
        ),
        _isp.ColumnDefinition(
          name: 'defaultTaxRateBasisPoints',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'taxRounding',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:InvoiceTaxRoundingMethod',
          columnDefault: '\'perLine\'',
        ),
        _isp.ColumnDefinition(
          name: 'numberPrefix',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
          columnDefault: '\'INV-\'',
        ),
        _isp.ColumnDefinition(
          name: 'numberWidth',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '4',
        ),
        _isp.ColumnDefinition(
          name: 'nextNumber',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '1',
        ),
        _isp.ColumnDefinition(
          name: 'remindersEnabled',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'true',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'invoice_profile_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'invoice_profile_entity_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'invoice_profile_logo_token_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'logoToken',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'journal',
      dartName: 'Journal',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'date',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'reference',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
          columnDefault: '\'\'',
        ),
        _isp.ColumnDefinition(
          name: 'narration',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'status',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:JournalStatus',
          columnDefault: '\'draft\'',
        ),
        _isp.ColumnDefinition(
          name: 'source',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:JournalSource',
          columnDefault: '\'manual\'',
        ),
        _isp.ColumnDefinition(
          name: 'sourceTransactionId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'sourceRevision',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'postedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'postedBy',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'reversalOfJournalId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'journal_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'journal_fk_1',
          columns: ['reversalOfJournalId'],
          referenceTable: 'journal',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.noAction,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'journal_entity_date_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'date',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'journal_entity_status_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'status',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'journal_source_transaction_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'sourceTransactionId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'sourceRevision',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'journal_reversal_of_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'reversalOfJournalId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'journal_line',
      dartName: 'JournalLine',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'journalId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'ledgerAccountId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'description',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'lineNumber',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'debitMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'creditMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'currencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'baseDebitMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'baseCreditMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'fxRate',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
          columnDefault: '\'1\'',
        ),
        _isp.ColumnDefinition(
          name: 'fxRateDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'fxRateSource',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:FxRateSource',
          columnDefault: '\'identity\'',
        ),
        _isp.ColumnDefinition(
          name: 'taxCode',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'journal_line_fk_0',
          columns: ['journalId'],
          referenceTable: 'journal',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'journal_line_fk_1',
          columns: ['ledgerAccountId'],
          referenceTable: 'ledger_account',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.noAction,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'journal_line_journal_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'journalId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'journal_line_ledger_account_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'ledgerAccountId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'journal_line_journal_line_number_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'journalId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'lineNumber',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'ledger_account',
      dartName: 'LedgerAccount',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'code',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'type',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:LedgerAccountType',
        ),
        _isp.ColumnDefinition(
          name: 'systemRole',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'openbudget_core:LedgerSystemRole?',
        ),
        _isp.ColumnDefinition(
          name: 'currencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'taxCategoryCode',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'archivedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'ledger_account_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'ledger_account_entity_code_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'code',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'ledger_account_entity_role_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'systemRole',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'ledger_period_lock',
      dartName: 'LedgerPeriodLock',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'lockDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'setBy',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'setAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'ledger_period_lock_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'ledger_period_lock_entity_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'life_goal',
      dartName: 'LifeGoal',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'envelopeId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'kind',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:LifeGoalKind',
        ),
        _isp.ColumnDefinition(
          name: 'title',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'targetMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'currencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'targetDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'answersJson',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'growthBps',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'life_goal_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'life_goal_fk_1',
          columns: ['envelopeId'],
          referenceTable: 'envelope',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'life_goal_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'life_preference',
      dartName: 'LifePreference',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'topic',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:LifePreferenceTopic',
        ),
        _isp.ColumnDefinition(
          name: 'statement',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'importance',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'questionKey',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'life_preference_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'life_preference_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'topic',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'life_preference_question_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'questionKey',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'monthly_allocation',
      dartName: 'MonthlyAllocation',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'envelopeId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'month',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'allocatedMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'monthly_allocation_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'monthly_allocation_fk_1',
          columns: ['envelopeId'],
          referenceTable: 'envelope',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'monthly_allocation_envelope_month_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'envelopeId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'month',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'monthly_allocation_entity_month_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'month',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'notice',
      dartName: 'Notice',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'kind',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:NoticeKind',
        ),
        _isp.ColumnDefinition(
          name: 'status',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:NoticeStatus',
          columnDefault: '\'open\'',
        ),
        _isp.ColumnDefinition(
          name: 'issuer',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'reference',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'currencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'fullAmountMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'issuedOn',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'offenceOn',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'stages',
          columnType: _isp.ColumnType.json,
          isNullable: false,
          dartType: 'List<openbudget_core:NoticeStage>',
        ),
        _isp.ColumnDefinition(
          name: 'deadlines',
          columnType: _isp.ColumnType.json,
          isNullable: false,
          dartType: 'List<openbudget_core:NoticeDeadline>',
        ),
        _isp.ColumnDefinition(
          name: 'appealTo',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'steps',
          columnType: _isp.ColumnType.json,
          isNullable: true,
          dartType: 'List<String>?',
        ),
        _isp.ColumnDefinition(
          name: 'paidMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'paidOn',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'remindByEmail',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'true',
        ),
        _isp.ColumnDefinition(
          name: 'lastRemindedOn',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'note',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'notice_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'notice_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'status',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'payee',
      dartName: 'Payee',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'payee_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'payee_entity_name_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'name',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'plaid_connection',
      dartName: 'PlaidConnection',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'plaidItemId',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'accessTokenCiphertext',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'accessTokenNonce',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'plaidInstitutionId',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'institutionName',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'transactionsCursor',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'syncStatus',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:SyncStatus',
          columnDefault: '\'pending\'',
        ),
        _isp.ColumnDefinition(
          name: 'lastSyncedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'lastSyncError',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'plaid_connection_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'plaid_connection_item_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'plaidItemId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'plaid_connection_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'project_draft',
      dartName: 'ProjectDraft',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'title',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'planJson',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'revision',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'project_draft_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'project_draft_fk_1',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'project_owner_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'updatedAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'purchase_decision',
      dartName: 'PurchaseDecision',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'title',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'projectId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'selectedPlan',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'planJson',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'revision',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'purchase_decision_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'purchase_decision_fk_1',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'purchase_decision_fk_2',
          columns: ['projectId'],
          referenceTable: 'project_draft',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'purchase_owner_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'updatedAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'purchase_reference',
      dartName: 'PurchaseReference',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'reference',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'detailsJson',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'purchase_reference_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'purchase_reference_fk_1',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'purchase_reference_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'reference',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'receipt_attachment',
      dartName: 'ReceiptAttachment',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'journalId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'fileName',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'mimeType',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'sizeBytes',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'expiresAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'inboxUpload',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'inboxKeptAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'digest',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'storagePath',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'optimized',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'originalSizeBytes',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'review',
          columnType: _isp.ColumnType.json,
          isNullable: true,
          dartType: 'protocol:ReceiptReview?',
        ),
        _isp.ColumnDefinition(
          name: 'title',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'pageCount',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'readDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'read',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'receipt_attachment_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'receipt_attachment_fk_1',
          columns: ['journalId'],
          referenceTable: 'journal',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'receipt_attachment_journal_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'journalId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'createdAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'receipt_attachment_expiry_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'expiresAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'receipt_attachment_inbox_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'inboxUpload',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'inboxKeptAt',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'id',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'recurring_transaction',
      dartName: 'RecurringTransaction',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'accountId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'payeeId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'envelopeId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'description',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'memo',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'amountMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'frequency',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:RecurrenceFrequency',
        ),
        _isp.ColumnDefinition(
          name: 'nextDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'endDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'isActive',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'true',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'recurring_transaction_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'recurring_transaction_fk_1',
          columns: ['accountId'],
          referenceTable: 'account',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'recurring_transaction_fk_2',
          columns: ['payeeId'],
          referenceTable: 'payee',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'recurring_transaction_fk_3',
          columns: ['envelopeId'],
          referenceTable: 'envelope',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'recurring_transaction_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'isActive',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'recurring_transaction_due_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'isActive',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'nextDate',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'solana_billing_challenge',
      dartName: 'SolanaBillingChallenge',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'message',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'expiresAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'usedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'solana_billing_challenge_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'solana_billing_challenge_user_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'solana_billing_challenge_message_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'message',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'stripe_customer',
      dartName: 'StripeCustomer',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'customerId',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'stripe_customer_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'stripe_customer_user_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'stripe_customer_customer_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'customerId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'tax_profile',
      dartName: 'TaxProfileRecord',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'profileJson',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'tax_profile_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'tax_profile_entity_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'transaction',
      dartName: 'Transaction',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'accountId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'date',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'amountMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'baseAmountMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'fxRate',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
          columnDefault: '\'1\'',
        ),
        _isp.ColumnDefinition(
          name: 'fxRateDate',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'fxRateSource',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:FxRateSource',
          columnDefault: '\'identity\'',
        ),
        _isp.ColumnDefinition(
          name: 'kind',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:TransactionKind',
          columnDefault: '\'standard\'',
        ),
        _isp.ColumnDefinition(
          name: 'status',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:TransactionStatus',
          columnDefault: '\'uncleared\'',
        ),
        _isp.ColumnDefinition(
          name: 'flag',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'protocol:TransactionFlag?',
        ),
        _isp.ColumnDefinition(
          name: 'payeeId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'description',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
          columnDefault: '\'\'',
        ),
        _isp.ColumnDefinition(
          name: 'memo',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'externalId',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'recurringTransactionId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'revision',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'transaction_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'transaction_fk_1',
          columns: ['accountId'],
          referenceTable: 'account',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'transaction_fk_2',
          columns: ['payeeId'],
          referenceTable: 'payee',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'transaction_fk_3',
          columns: ['recurringTransactionId'],
          referenceTable: 'recurring_transaction',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.setNull,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'transaction_entity_date_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'date',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'transaction_account_date_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'accountId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'date',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'transaction_payee_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'payeeId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'transaction_recurring_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'recurringTransactionId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'transaction_account_external_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'accountId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'externalId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'transaction_line',
      dartName: 'TransactionLine',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'transactionId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'amountMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'baseAmountMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'envelopeId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'ledgerAccountId',
          columnType: _isp.ColumnType.uuid,
          isNullable: true,
          dartType: 'UuidValue?',
        ),
        _isp.ColumnDefinition(
          name: 'taxCategoryCode',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'businessUsePercent',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'salesTaxMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'memo',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'sortOrder',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
          columnDefault: '0',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'transaction_line_fk_0',
          columns: ['transactionId'],
          referenceTable: 'transaction',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'transaction_line_fk_1',
          columns: ['envelopeId'],
          referenceTable: 'envelope',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.noAction,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'transaction_line_fk_2',
          columns: ['ledgerAccountId'],
          referenceTable: 'ledger_account',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.noAction,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'transaction_line_transaction_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'transactionId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'transaction_line_envelope_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'envelopeId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'transaction_line_ledger_account_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'ledgerAccountId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'transaction_rule',
      dartName: 'TransactionRule',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'payeeId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'envelopeId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'enabled',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'true',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'transaction_rule_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'transaction_rule_fk_1',
          columns: ['payeeId'],
          referenceTable: 'payee',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'transaction_rule_fk_2',
          columns: ['envelopeId'],
          referenceTable: 'envelope',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'transaction_rule_entity_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'transaction_rule_payee_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'payeeId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'transfer',
      dartName: 'Transfer',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'fromTransactionId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'toTransactionId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'transfer_fk_0',
          columns: ['fromTransactionId'],
          referenceTable: 'transaction',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'transfer_fk_1',
          columns: ['toTransactionId'],
          referenceTable: 'transaction',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'transfer_from_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'fromTransactionId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'transfer_to_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'toTransactionId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'user_settings',
      dartName: 'UserSettings',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'reportingCurrencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'privateGuide',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'user_settings_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'user_settings_user_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'wallet',
      dartName: 'Wallet',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'entityId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'accountId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'network',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:WalletNetwork',
        ),
        _isp.ColumnDefinition(
          name: 'address',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'scanNetworks',
          columnType: _isp.ColumnType.json,
          isNullable: true,
          dartType: 'List<openbudget_core:WalletNetwork>?',
        ),
        _isp.ColumnDefinition(
          name: 'descriptorCiphertext',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'descriptorNonce',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'label',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'lastSignature',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'syncStatus',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:SyncStatus',
          columnDefault: '\'pending\'',
        ),
        _isp.ColumnDefinition(
          name: 'lastSyncedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'lastSyncError',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'wallet_fk_0',
          columns: ['entityId'],
          referenceTable: 'entity',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
        _isp.ForeignKeyDefinition(
          constraintName: 'wallet_fk_1',
          columns: ['accountId'],
          referenceTable: 'account',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'wallet_account_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'accountId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'wallet_entity_network_address_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'entityId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'network',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'address',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'wallet_address_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'address',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'wallet_holding',
      dartName: 'WalletHolding',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'walletId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'network',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:WalletNetwork',
        ),
        _isp.ColumnDefinition(
          name: 'assetId',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'position',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:HoldingPosition',
          columnDefault: '\'available\'',
        ),
        _isp.ColumnDefinition(
          name: 'symbol',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'name',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'tokenProgram',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'decimals',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'quantityRaw',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'BigInt',
        ),
        _isp.ColumnDefinition(
          name: 'isNft',
          columnType: _isp.ColumnType.boolean,
          isNullable: false,
          dartType: 'bool',
          columnDefault: 'false',
        ),
        _isp.ColumnDefinition(
          name: 'spamVerdict',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:SpamVerdict',
          columnDefault: '\'clean\'',
        ),
        _isp.ColumnDefinition(
          name: 'priceCurrencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'unitPrice',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'valueMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'priceSource',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'protocol:PriceSource?',
        ),
        _isp.ColumnDefinition(
          name: 'priceQuality',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'protocol:PriceQuality',
          columnDefault: '\'unpriced\'',
        ),
        _isp.ColumnDefinition(
          name: 'priceConfidence',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'protocol:Confidence?',
        ),
        _isp.ColumnDefinition(
          name: 'priceAsOf',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'costBasisMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'realizedPnlMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'pnlAsOf',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'metadataJson',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'wallet_holding_fk_0',
          columns: ['walletId'],
          referenceTable: 'wallet',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'wallet_holding_wallet_asset_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'walletId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'network',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'assetId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'position',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'wallet_holding_asset_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'network',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'assetId',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'wallet_network_state',
      dartName: 'WalletNetworkState',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'walletId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'network',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:WalletNetwork',
        ),
        _isp.ColumnDefinition(
          name: 'lastReadAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'lastError',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'historyCursor',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'wallet_network_state_fk_0',
          columns: ['walletId'],
          referenceTable: 'wallet',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'wallet_network_state_wallet_network_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'walletId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'network',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'wallet_preview_rate_window',
      dartName: 'WalletPreviewRateWindow',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'userId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'windowStart',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
        ),
        _isp.ColumnDefinition(
          name: 'requestCount',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'wallet_preview_rate_window_fk_0',
          columns: ['userId'],
          referenceTable: 'serverpod_auth_core_user',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'wallet_preview_rate_window_user_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'userId',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    _isp.TableDefinition(
      name: 'wallet_transaction',
      dartName: 'WalletTransaction',
      schema: 'public',
      module: 'openbudget',
      columns: [
        _isp.ColumnDefinition(
          name: 'id',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue?',
          columnDefault: 'random_v7',
        ),
        _isp.ColumnDefinition(
          name: 'walletId',
          columnType: _isp.ColumnType.uuid,
          isNullable: false,
          dartType: 'UuidValue',
        ),
        _isp.ColumnDefinition(
          name: 'network',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'openbudget_core:WalletNetwork',
        ),
        _isp.ColumnDefinition(
          name: 'signature',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'slot',
          columnType: _isp.ColumnType.bigint,
          isNullable: false,
          dartType: 'int',
        ),
        _isp.ColumnDefinition(
          name: 'occurredAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: true,
          dartType: 'DateTime?',
        ),
        _isp.ColumnDefinition(
          name: 'description',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'txType',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'source',
          columnType: _isp.ColumnType.text,
          isNullable: false,
          dartType: 'String',
        ),
        _isp.ColumnDefinition(
          name: 'interpretationConfidence',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'protocol:Confidence?',
        ),
        _isp.ColumnDefinition(
          name: 'programsJson',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'nativeTransfersJson',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'tokenTransfersJson',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'pnlCurrencyCode',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'costBasisMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'proceedsMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'realizedPnlMinor',
          columnType: _isp.ColumnType.bigint,
          isNullable: true,
          dartType: 'int?',
        ),
        _isp.ColumnDefinition(
          name: 'category',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'tags',
          columnType: _isp.ColumnType.json,
          isNullable: true,
          dartType: 'List<String>?',
        ),
        _isp.ColumnDefinition(
          name: 'memo',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'rawJson',
          columnType: _isp.ColumnType.text,
          isNullable: true,
          dartType: 'String?',
        ),
        _isp.ColumnDefinition(
          name: 'createdAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
        _isp.ColumnDefinition(
          name: 'updatedAt',
          columnType: _isp.ColumnType.timestampWithoutTimeZone,
          isNullable: false,
          dartType: 'DateTime',
          columnDefault: 'now',
        ),
      ],
      foreignKeys: [
        _isp.ForeignKeyDefinition(
          constraintName: 'wallet_transaction_fk_0',
          columns: ['walletId'],
          referenceTable: 'wallet',
          referenceTableSchema: 'public',
          referenceColumns: ['id'],
          onUpdate: _isp.ForeignKeyAction.noAction,
          onDelete: _isp.ForeignKeyAction.cascade,
          matchType: null,
        ),
      ],
      indexes: [
        _isp.IndexDefinition(
          indexName: 'wallet_transaction_wallet_signature_unique_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'walletId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'network',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'signature',
            ),
          ],
          type: 'btree',
          isUnique: true,
          isPrimary: false,
        ),
        _isp.IndexDefinition(
          indexName: 'wallet_transaction_wallet_time_idx',
          tableSpace: null,
          elements: [
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'walletId',
            ),
            _isp.IndexElementDefinition(
              type: _isp.IndexElementDefinitionType.column,
              definition: 'occurredAt',
            ),
          ],
          type: 'btree',
          isUnique: false,
          isPrimary: false,
        ),
      ],
      managed: true,
    ),
    ..._iais.Protocol.targetTableDefinitions,
    ..._iacs.Protocol.targetTableDefinitions,
    ..._ifz8weqz.Protocol() is _is.DatabaseSerializationManager
        ? (_ifz8weqz.Protocol() as _is.DatabaseSerializationManager)
              .getTargetTableDefinitions()
        : [],
    ..._isp.Protocol.targetTableDefinitions,
  ];

  static String? getClassNameFromObjectJson(dynamic data) =>
      _is.ProtocolDeserialization.readClassName(data);

  @override
  T deserialize<T>(
    dynamic data, [
    Type? t,
  ]) {
    t ??= T;
    final rawDataClassName = _is.ProtocolDeserialization.readClassName(data);
    final dataClassName = rawDataClassName;
    if (dataClassName != null && dataClassName != getClassNameForType(t)) {
      try {
        return deserializeByClassName({
          'className': dataClassName,
          'data': data,
        });
      } on _is.DeserializationClassNameNotFoundException catch (_) {
        // If the className is not recognized (e.g., older client receiving
        // data with a new subtype), fall back to deserializing without the
        // className, using the expected type T.
      }
    }

    if (t == _iz2jf14v.Account) {
      return _iz2jf14v.Account.fromJson(data) as T;
    }
    if (t == _i53yl4yp.AccountBalancesView) {
      return _i53yl4yp.AccountBalancesView.fromJson(data) as T;
    }
    if (t == _i87oqvv1.AccountValuation) {
      return _i87oqvv1.AccountValuation.fromJson(data) as T;
    }
    if (t == _ig9cy6ku.ValuationSource) {
      return _ig9cy6ku.ValuationSource.fromJson(data) as T;
    }
    if (t == _i8g2gx4m.AgentCitation) {
      return _i8g2gx4m.AgentCitation.fromJson(data) as T;
    }
    if (t == _isfmgqgu.AgentConversation) {
      return _isfmgqgu.AgentConversation.fromJson(data) as T;
    }
    if (t == _i769eo9u.AgentEvent) {
      return _i769eo9u.AgentEvent.fromJson(data) as T;
    }
    if (t == _iyhb15ax.AgentEventKind) {
      return _iyhb15ax.AgentEventKind.fromJson(data) as T;
    }
    if (t == _inwxyid7.AgentMessage) {
      return _inwxyid7.AgentMessage.fromJson(data) as T;
    }
    if (t == _iy2njbiw.AgentMessageRole) {
      return _iy2njbiw.AgentMessageRole.fromJson(data) as T;
    }
    if (t == _iqh65hzq.AgentProposal) {
      return _iqh65hzq.AgentProposal.fromJson(data) as T;
    }
    if (t == _idxyy01n.AgentProposalKind) {
      return _idxyy01n.AgentProposalKind.fromJson(data) as T;
    }
    if (t == _iksk16ej.AgentProposalStatus) {
      return _iksk16ej.AgentProposalStatus.fromJson(data) as T;
    }
    if (t == _ic667156.AgentProvider) {
      return _ic667156.AgentProvider.fromJson(data) as T;
    }
    if (t == _ipqgbdtd.AgentProviderSettings) {
      return _ipqgbdtd.AgentProviderSettings.fromJson(data) as T;
    }
    if (t == _i0760q1h.AgentProviderSettingsView) {
      return _i0760q1h.AgentProviderSettingsView.fromJson(data) as T;
    }
    if (t == _i4sa9v23.AgentUsagePurpose) {
      return _i4sa9v23.AgentUsagePurpose.fromJson(data) as T;
    }
    if (t == _igo4k2bu.AgentUsageRecord) {
      return _igo4k2bu.AgentUsageRecord.fromJson(data) as T;
    }
    if (t == _ivok33cy.AgentUsageReservation) {
      return _ivok33cy.AgentUsageReservation.fromJson(data) as T;
    }
    if (t == _iw3znqik.AgentUsageReservationState) {
      return _iw3znqik.AgentUsageReservationState.fromJson(data) as T;
    }
    if (t == _ipqjijih.AgentUsageView) {
      return _ipqjijih.AgentUsageView.fromJson(data) as T;
    }
    if (t == _i8betnj7.AgentAccessToken) {
      return _i8betnj7.AgentAccessToken.fromJson(data) as T;
    }
    if (t == _iis6jewo.AgentAccessTokenCreated) {
      return _iis6jewo.AgentAccessTokenCreated.fromJson(data) as T;
    }
    if (t == _i4mcrc97.AgentAccessTokenView) {
      return _i4mcrc97.AgentAccessTokenView.fromJson(data) as T;
    }
    if (t == _ijwp5oh1.AgentAccessLevel) {
      return _ijwp5oh1.AgentAccessLevel.fromJson(data) as T;
    }
    if (t == _iv8rgh56.AgentConnectionView) {
      return _iv8rgh56.AgentConnectionView.fromJson(data) as T;
    }
    if (t == _iqz7b7iz.AgentOAuthClient) {
      return _iqz7b7iz.AgentOAuthClient.fromJson(data) as T;
    }
    if (t == _iuu4nkml.AgentOAuthConsentView) {
      return _iuu4nkml.AgentOAuthConsentView.fromJson(data) as T;
    }
    if (t == _ij3qsi27.AgentOAuthDecision) {
      return _ij3qsi27.AgentOAuthDecision.fromJson(data) as T;
    }
    if (t == _ics6i9qq.AgentOAuthGrant) {
      return _ics6i9qq.AgentOAuthGrant.fromJson(data) as T;
    }
    if (t == _i0r4x05k.AgentOAuthRegistration) {
      return _i0r4x05k.AgentOAuthRegistration.fromJson(data) as T;
    }
    if (t == _ijin0210.AgentOAuthRequest) {
      return _ijin0210.AgentOAuthRequest.fromJson(data) as T;
    }
    if (t == _iufeehk4.AgentView) {
      return _iufeehk4.AgentView.fromJson(data) as T;
    }
    if (t == _i09068cv.AgentViewDocument) {
      return _i09068cv.AgentViewDocument.fromJson(data) as T;
    }
    if (t == _iqje9mi5.AuditAction) {
      return _iqje9mi5.AuditAction.fromJson(data) as T;
    }
    if (t == _ijhj7cd7.AuditEvent) {
      return _ijhj7cd7.AuditEvent.fromJson(data) as T;
    }
    if (t == _i2sn5a56.AuditSubject) {
      return _i2sn5a56.AuditSubject.fromJson(data) as T;
    }
    if (t == _iq2w1sa5.Entitlement) {
      return _iq2w1sa5.Entitlement.fromJson(data) as T;
    }
    if (t == _ipnf4x0i.EntitlementSource) {
      return _ipnf4x0i.EntitlementSource.fromJson(data) as T;
    }
    if (t == _imqwzx9j.EntitlementStatus) {
      return _imqwzx9j.EntitlementStatus.fromJson(data) as T;
    }
    if (t == _iw7l0hzr.SolanaBillingChallenge) {
      return _iw7l0hzr.SolanaBillingChallenge.fromJson(data) as T;
    }
    if (t == _iwxkomal.SolanaPlanView) {
      return _iwxkomal.SolanaPlanView.fromJson(data) as T;
    }
    if (t == _in1nt6tx.StripeCustomer) {
      return _in1nt6tx.StripeCustomer.fromJson(data) as T;
    }
    if (t == _iouaddet.AllocationInput) {
      return _iouaddet.AllocationInput.fromJson(data) as T;
    }
    if (t == _ixyov90t.BudgetMonthSummary) {
      return _ixyov90t.BudgetMonthSummary.fromJson(data) as T;
    }
    if (t == _ihanl5km.BudgetMonthView) {
      return _ihanl5km.BudgetMonthView.fromJson(data) as T;
    }
    if (t == _ii8h2sft.EnvelopeMonthView) {
      return _ii8h2sft.EnvelopeMonthView.fromJson(data) as T;
    }
    if (t == _i01fne9j.BudgetTemplate) {
      return _i01fne9j.BudgetTemplate.fromJson(data) as T;
    }
    if (t == _iagnrffn.BudgetTemplateLine) {
      return _iagnrffn.BudgetTemplateLine.fromJson(data) as T;
    }
    if (t == _iwxpkdmg.Category) {
      return _iwxpkdmg.Category.fromJson(data) as T;
    }
    if (t == _i4zfq652.Confidence) {
      return _i4zfq652.Confidence.fromJson(data) as T;
    }
    if (t == _iynfhhr3.SyncStatus) {
      return _iynfhhr3.SyncStatus.fromJson(data) as T;
    }
    if (t == _ifkkj8i4.DataImport) {
      return _ifkkj8i4.DataImport.fromJson(data) as T;
    }
    if (t == _ioc0mxum.DataImportAccountView) {
      return _ioc0mxum.DataImportAccountView.fromJson(data) as T;
    }
    if (t == _ilr4dxr8.DataImportBlob) {
      return _ilr4dxr8.DataImportBlob.fromJson(data) as T;
    }
    if (t == _ivweouxc.DataImportLink) {
      return _ivweouxc.DataImportLink.fromJson(data) as T;
    }
    if (t == _iwmwzzqo.DataImportNote) {
      return _iwmwzzqo.DataImportNote.fromJson(data) as T;
    }
    if (t == _iyla2pog.DataImportProgress) {
      return _iyla2pog.DataImportProgress.fromJson(data) as T;
    }
    if (t == _in514vlh.DataImportSource) {
      return _in514vlh.DataImportSource.fromJson(data) as T;
    }
    if (t == _i7poheen.DataImportStatus) {
      return _i7poheen.DataImportStatus.fromJson(data) as T;
    }
    if (t == _iilszce7.DataImportSummary) {
      return _iilszce7.DataImportSummary.fromJson(data) as T;
    }
    if (t == _i0pgdgto.YnabPlanChoice) {
      return _i0pgdgto.YnabPlanChoice.fromJson(data) as T;
    }
    if (t == _i8zowsb0.YnabPlanList) {
      return _i8zowsb0.YnabPlanList.fromJson(data) as T;
    }
    if (t == _i03vgs6n.ChangeScope) {
      return _i03vgs6n.ChangeScope.fromJson(data) as T;
    }
    if (t == _iamyw1yn.Entity) {
      return _iamyw1yn.Entity.fromJson(data) as T;
    }
    if (t == _is12mxpv.EntityChangedEvent) {
      return _is12mxpv.EntityChangedEvent.fromJson(data) as T;
    }
    if (t == _ihqn2h4c.EntitySummaryView) {
      return _ihqn2h4c.EntitySummaryView.fromJson(data) as T;
    }
    if (t == _ifl4yivq.EnvelopeGoal) {
      return _ifl4yivq.EnvelopeGoal.fromJson(data) as T;
    }
    if (t == _i61aeoqs.EnvelopeGoalKind) {
      return _i61aeoqs.EnvelopeGoalKind.fromJson(data) as T;
    }
    if (t == _ikt21dfw.Envelope) {
      return _ikt21dfw.Envelope.fromJson(data) as T;
    }
    if (t == _iozei2bz.AgentAllowanceExhaustedException) {
      return _iozei2bz.AgentAllowanceExhaustedException.fromJson(data) as T;
    }
    if (t == _iurccglg.AgentProviderException) {
      return _iurccglg.AgentProviderException.fromJson(data) as T;
    }
    if (t == _i6p28blo.AgentProviderUnavailableException) {
      return _i6p28blo.AgentProviderUnavailableException.fromJson(data) as T;
    }
    if (t == _io2kod1y.AuthenticationRequiredException) {
      return _io2kod1y.AuthenticationRequiredException.fromJson(data) as T;
    }
    if (t == _i9zkhl6f.BillingProviderException) {
      return _i9zkhl6f.BillingProviderException.fromJson(data) as T;
    }
    if (t == _i5kq7itn.BillingRailUnavailableException) {
      return _i5kq7itn.BillingRailUnavailableException.fromJson(data) as T;
    }
    if (t == _ik3lny6q.EntitlementRequiredException) {
      return _ik3lny6q.EntitlementRequiredException.fromJson(data) as T;
    }
    if (t == _iha6yc5u.ForbiddenException) {
      return _iha6yc5u.ForbiddenException.fromJson(data) as T;
    }
    if (t == _if5umnl3.FxRateUnavailableException) {
      return _if5umnl3.FxRateUnavailableException.fromJson(data) as T;
    }
    if (t == _i2i3p91c.JournalDraftChangedException) {
      return _i2i3p91c.JournalDraftChangedException.fromJson(data) as T;
    }
    if (t == _izob2ctl.NotFoundException) {
      return _izob2ctl.NotFoundException.fromJson(data) as T;
    }
    if (t == _i4yu9vcq.TaxRulesUnavailableException) {
      return _i4yu9vcq.TaxRulesUnavailableException.fromJson(data) as T;
    }
    if (t == _igpdbyom.ValidationException) {
      return _igpdbyom.ValidationException.fromJson(data) as T;
    }
    if (t == _i4nmh6wd.WalletPreviewRateLimitedException) {
      return _i4nmh6wd.WalletPreviewRateLimitedException.fromJson(data) as T;
    }
    if (t == _iuflqeka.FxBackfillFutureCallFetchModel) {
      return _iuflqeka.FxBackfillFutureCallFetchModel.fromJson(data) as T;
    }
    if (t == _i8cxakqz.FxLatestSnapshot) {
      return _i8cxakqz.FxLatestSnapshot.fromJson(data) as T;
    }
    if (t == _ifsg8hc8.FxProvider) {
      return _ifsg8hc8.FxProvider.fromJson(data) as T;
    }
    if (t == _i8bj7347.FxQuoteView) {
      return _i8bj7347.FxQuoteView.fromJson(data) as T;
    }
    if (t == _i46rvf1t.FxRate) {
      return _i46rvf1t.FxRate.fromJson(data) as T;
    }
    if (t == _i15udi7x.FxRateQuote) {
      return _i15udi7x.FxRateQuote.fromJson(data) as T;
    }
    if (t == _idawswl5.GoalAdjustmentView) {
      return _idawswl5.GoalAdjustmentView.fromJson(data) as T;
    }
    if (t == _ilbew294.GoalIllustrationView) {
      return _ilbew294.GoalIllustrationView.fromJson(data) as T;
    }
    if (t == _iyudl84j.GoalInputView) {
      return _iyudl84j.GoalInputView.fromJson(data) as T;
    }
    if (t == _iwzo9jpi.GoalPlanRequest) {
      return _iwzo9jpi.GoalPlanRequest.fromJson(data) as T;
    }
    if (t == _ijwnnn4s.GoalPlanView) {
      return _ijwnnn4s.GoalPlanView.fromJson(data) as T;
    }
    if (t == _iekkgp9q.GoalSourceView) {
      return _iekkgp9q.GoalSourceView.fromJson(data) as T;
    }
    if (t == _ikln8egz.GoalStartView) {
      return _ikln8egz.GoalStartView.fromJson(data) as T;
    }
    if (t == _ifxkkcvq.GoalSuggestionView) {
      return _ifxkkcvq.GoalSuggestionView.fromJson(data) as T;
    }
    if (t == _in12f4ex.GoalTemplateView) {
      return _in12f4ex.GoalTemplateView.fromJson(data) as T;
    }
    if (t == _ii4xxxef.IncomeIdeaView) {
      return _ii4xxxef.IncomeIdeaView.fromJson(data) as T;
    }
    if (t == _iinxg4w7.IncomeIdeasView) {
      return _iinxg4w7.IncomeIdeasView.fromJson(data) as T;
    }
    if (t == _i629rbc4.LifeGoal) {
      return _i629rbc4.LifeGoal.fromJson(data) as T;
    }
    if (t == _igjfd3zu.LifeGoalKind) {
      return _igjfd3zu.LifeGoalKind.fromJson(data) as T;
    }
    if (t == _i2pfdkbh.LifeGoalView) {
      return _i2pfdkbh.LifeGoalView.fromJson(data) as T;
    }
    if (t == _i2mb1wlt.PayBenchmarkView) {
      return _i2mb1wlt.PayBenchmarkView.fromJson(data) as T;
    }
    if (t == _i1zxd9tk.SpendingQuestionView) {
      return _i1zxd9tk.SpendingQuestionView.fromJson(data) as T;
    }
    if (t == _ij92xyhg.BigCostOutcomeView) {
      return _ij92xyhg.BigCostOutcomeView.fromJson(data) as T;
    }
    if (t == _idiirwo5.ImagineChangeKind) {
      return _idiirwo5.ImagineChangeKind.fromJson(data) as T;
    }
    if (t == _ib3d4r3h.ImagineChoiceView) {
      return _ib3d4r3h.ImagineChoiceView.fromJson(data) as T;
    }
    if (t == _iuz810ds.ImagineIdeaView) {
      return _iuz810ds.ImagineIdeaView.fromJson(data) as T;
    }
    if (t == _ihuj3vhi.ImagineInputView) {
      return _ihuj3vhi.ImagineInputView.fromJson(data) as T;
    }
    if (t == _i09en1d1.ImagineRequest) {
      return _i09en1d1.ImagineRequest.fromJson(data) as T;
    }
    if (t == _iyhanjym.ImagineSourceView) {
      return _iyhanjym.ImagineSourceView.fromJson(data) as T;
    }
    if (t == _i4xkrujn.ImagineStartView) {
      return _i4xkrujn.ImagineStartView.fromJson(data) as T;
    }
    if (t == _i8mm9rke.ImagineWorkKind) {
      return _i8mm9rke.ImagineWorkKind.fromJson(data) as T;
    }
    if (t == _il7d0tzo.ImaginedBudgetLineView) {
      return _il7d0tzo.ImaginedBudgetLineView.fromJson(data) as T;
    }
    if (t == _izov5ds2.ImaginedChangeInput) {
      return _izov5ds2.ImaginedChangeInput.fromJson(data) as T;
    }
    if (t == _i4nrenbm.ImaginedFutureView) {
      return _i4nrenbm.ImaginedFutureView.fromJson(data) as T;
    }
    if (t == _iq8v6nbp.ImaginedScenario) {
      return _iq8v6nbp.ImaginedScenario.fromJson(data) as T;
    }
    if (t == _ieh0yveh.ImaginedYearView) {
      return _ieh0yveh.ImaginedYearView.fromJson(data) as T;
    }
    if (t == _ird5tc3p.TakeHomeLineView) {
      return _ird5tc3p.TakeHomeLineView.fromJson(data) as T;
    }
    if (t == _ivnlubr4.TakeHomeView) {
      return _ivnlubr4.TakeHomeView.fromJson(data) as T;
    }
    if (t == _ikgmcjq7.Institution) {
      return _ikgmcjq7.Institution.fromJson(data) as T;
    }
    if (t == _iclizrec.InstitutionLocation) {
      return _iclizrec.InstitutionLocation.fromJson(data) as T;
    }
    if (t == _irktx9wy.Contact) {
      return _irktx9wy.Contact.fromJson(data) as T;
    }
    if (t == _ieo52hxk.ContactInput) {
      return _ieo52hxk.ContactInput.fromJson(data) as T;
    }
    if (t == _i90qtcko.ExpectedInvoiceIncomeView) {
      return _i90qtcko.ExpectedInvoiceIncomeView.fromJson(data) as T;
    }
    if (t == _ito1mt8v.Invoice) {
      return _ito1mt8v.Invoice.fromJson(data) as T;
    }
    if (t == _iboc36sz.InvoiceCurrencyTotalView) {
      return _iboc36sz.InvoiceCurrencyTotalView.fromJson(data) as T;
    }
    if (t == _icczakah.InvoiceDelivery) {
      return _icczakah.InvoiceDelivery.fromJson(data) as T;
    }
    if (t == _iuovx7io.InvoiceDeliveryKind) {
      return _iuovx7io.InvoiceDeliveryKind.fromJson(data) as T;
    }
    if (t == _ifje9e7g.InvoiceDisplayState) {
      return _ifje9e7g.InvoiceDisplayState.fromJson(data) as T;
    }
    if (t == _ifpoms2i.InvoiceDraftInput) {
      return _ifpoms2i.InvoiceDraftInput.fromJson(data) as T;
    }
    if (t == _ip0bsqst.InvoiceLine) {
      return _ip0bsqst.InvoiceLine.fromJson(data) as T;
    }
    if (t == _i0iogayq.InvoiceLineInput) {
      return _i0iogayq.InvoiceLineInput.fromJson(data) as T;
    }
    if (t == _iiutgdz3.InvoiceLineTaxKind) {
      return _iiutgdz3.InvoiceLineTaxKind.fromJson(data) as T;
    }
    if (t == _ihl8cxh6.InvoiceListItem) {
      return _ihl8cxh6.InvoiceListItem.fromJson(data) as T;
    }
    if (t == _izc8j32w.InvoiceListView) {
      return _izc8j32w.InvoiceListView.fromJson(data) as T;
    }
    if (t == _inch4yaj.InvoicePayment) {
      return _inch4yaj.InvoicePayment.fromJson(data) as T;
    }
    if (t == _iuf7ady8.InvoiceProfile) {
      return _iuf7ady8.InvoiceProfile.fromJson(data) as T;
    }
    if (t == _i4ohtbm3.InvoiceProfileInput) {
      return _i4ohtbm3.InvoiceProfileInput.fromJson(data) as T;
    }
    if (t == _ieagfwzz.InvoiceProfileView) {
      return _ieagfwzz.InvoiceProfileView.fromJson(data) as T;
    }
    if (t == _iis47blz.InvoiceSource) {
      return _iis47blz.InvoiceSource.fromJson(data) as T;
    }
    if (t == _it9d6hm1.InvoiceStatus) {
      return _it9d6hm1.InvoiceStatus.fromJson(data) as T;
    }
    if (t == _ixlwp6px.InvoiceTaxRoundingMethod) {
      return _ixlwp6px.InvoiceTaxRoundingMethod.fromJson(data) as T;
    }
    if (t == _isoresp1.InvoiceTaxSummaryView) {
      return _isoresp1.InvoiceTaxSummaryView.fromJson(data) as T;
    }
    if (t == _ijzylexe.InvoiceView) {
      return _ijzylexe.InvoiceView.fromJson(data) as T;
    }
    if (t == _iqqjzj2w.Journal) {
      return _iqqjzj2w.Journal.fromJson(data) as T;
    }
    if (t == _ir2x9nup.JournalDraftConfirmation) {
      return _ir2x9nup.JournalDraftConfirmation.fromJson(data) as T;
    }
    if (t == _i6l0fo54.JournalLine) {
      return _i6l0fo54.JournalLine.fromJson(data) as T;
    }
    if (t == _id7zp91q.JournalLineInput) {
      return _id7zp91q.JournalLineInput.fromJson(data) as T;
    }
    if (t == _ivazbnnp.LedgerAccount) {
      return _ivazbnnp.LedgerAccount.fromJson(data) as T;
    }
    if (t == _i7t4btg4.LedgerPeriodLock) {
      return _i7t4btg4.LedgerPeriodLock.fromJson(data) as T;
    }
    if (t == _i5gsx3ds.TrialBalanceRowView) {
      return _i5gsx3ds.TrialBalanceRowView.fromJson(data) as T;
    }
    if (t == _i7q128aw.TrialBalanceView) {
      return _i7q128aw.TrialBalanceView.fromJson(data) as T;
    }
    if (t == _it063edt.EntityInvite) {
      return _it063edt.EntityInvite.fromJson(data) as T;
    }
    if (t == _i8sv94iu.EntityInviteCreated) {
      return _i8sv94iu.EntityInviteCreated.fromJson(data) as T;
    }
    if (t == _irsb8bau.EntityInvitePreview) {
      return _irsb8bau.EntityInvitePreview.fromJson(data) as T;
    }
    if (t == _i4ixpnmw.EntityInviteView) {
      return _i4ixpnmw.EntityInviteView.fromJson(data) as T;
    }
    if (t == _i13bpocy.EntityMember) {
      return _i13bpocy.EntityMember.fromJson(data) as T;
    }
    if (t == _iiz42416.EntityMemberView) {
      return _iiz42416.EntityMemberView.fromJson(data) as T;
    }
    if (t == _iu532oub.EntityRole) {
      return _iu532oub.EntityRole.fromJson(data) as T;
    }
    if (t == _igdgld5u.MonthlyAllocation) {
      return _igdgld5u.MonthlyAllocation.fromJson(data) as T;
    }
    if (t == _itjvsy9x.FineReviewCurrencyView) {
      return _itjvsy9x.FineReviewCurrencyView.fromJson(data) as T;
    }
    if (t == _iyx840oh.FineReviewLineView) {
      return _iyx840oh.FineReviewLineView.fromJson(data) as T;
    }
    if (t == _imxwk3jt.FineReviewView) {
      return _imxwk3jt.FineReviewView.fromJson(data) as T;
    }
    if (t == _is7ha23q.Notice) {
      return _is7ha23q.Notice.fromJson(data) as T;
    }
    if (t == _i96lg6oj.NoticeDraft) {
      return _i96lg6oj.NoticeDraft.fromJson(data) as T;
    }
    if (t == _ignezpci.Payee) {
      return _ignezpci.Payee.fromJson(data) as T;
    }
    if (t == _i1vmvtrm.PlaidConnection) {
      return _i1vmvtrm.PlaidConnection.fromJson(data) as T;
    }
    if (t == _ikix5u8n.PrivateAiStatus) {
      return _ikix5u8n.PrivateAiStatus.fromJson(data) as T;
    }
    if (t == _i1bis6rt.PrivateGuide) {
      return _i1bis6rt.PrivateGuide.fromJson(data) as T;
    }
    if (t == _izdveuq1.ProjectDraft) {
      return _izdveuq1.ProjectDraft.fromJson(data) as T;
    }
    if (t == _iihbx3e0.PurchaseDecision) {
      return _iihbx3e0.PurchaseDecision.fromJson(data) as T;
    }
    if (t == _is2plg7u.PurchaseReference) {
      return _is2plg7u.PurchaseReference.fromJson(data) as T;
    }
    if (t == _i4nn7aei.CarFinanceType) {
      return _i4nn7aei.CarFinanceType.fromJson(data) as T;
    }
    if (t == _izfz06qu.CarOptionInput) {
      return _izfz06qu.CarOptionInput.fromJson(data) as T;
    }
    if (t == _icz5q7ga.CarOptionView) {
      return _icz5q7ga.CarOptionView.fromJson(data) as T;
    }
    if (t == _i5ydv691.CarPlanRequest) {
      return _i5ydv691.CarPlanRequest.fromJson(data) as T;
    }
    if (t == _il3cvcn4.CarPlanView) {
      return _il3cvcn4.CarPlanView.fromJson(data) as T;
    }
    if (t == _ixabveh2.EquityPointView) {
      return _ixabveh2.EquityPointView.fromJson(data) as T;
    }
    if (t == _i979ko1h.GrowthCaseView) {
      return _i979ko1h.GrowthCaseView.fromJson(data) as T;
    }
    if (t == _ioqywhyt.HomeBuyerType) {
      return _ioqywhyt.HomeBuyerType.fromJson(data) as T;
    }
    if (t == _i78n6aiq.HomePlanRequest) {
      return _i78n6aiq.HomePlanRequest.fromJson(data) as T;
    }
    if (t == _ij05ws5f.HomePlanView) {
      return _ij05ws5f.HomePlanView.fromJson(data) as T;
    }
    if (t == _i8gtg4qz.HousePriceTrendView) {
      return _i8gtg4qz.HousePriceTrendView.fromJson(data) as T;
    }
    if (t == _iwqk2tdt.LifePreference) {
      return _iwqk2tdt.LifePreference.fromJson(data) as T;
    }
    if (t == _i5peq1ex.LifePreferenceTopic) {
      return _i5peq1ex.LifePreferenceTopic.fromJson(data) as T;
    }
    if (t == _iz099vkq.MortgageRepayment) {
      return _iz099vkq.MortgageRepayment.fromJson(data) as T;
    }
    if (t == _imjs2tlg.PlanCheckView) {
      return _imjs2tlg.PlanCheckView.fromJson(data) as T;
    }
    if (t == _icofyg6a.PlanCutView) {
      return _icofyg6a.PlanCutView.fromJson(data) as T;
    }
    if (t == _i5ormlco.PlanMonthView) {
      return _i5ormlco.PlanMonthView.fromJson(data) as T;
    }
    if (t == _iyfyb9wr.PlanSourceView) {
      return _iyfyb9wr.PlanSourceView.fromJson(data) as T;
    }
    if (t == _i30oj5nz.PurchaseReasonInput) {
      return _i30oj5nz.PurchaseReasonInput.fromJson(data) as T;
    }
    if (t == _ii8b7mab.PurchaseWhatIfView) {
      return _ii8b7mab.PurchaseWhatIfView.fromJson(data) as T;
    }
    if (t == _iejetk6y.RentBuyPointView) {
      return _iejetk6y.RentBuyPointView.fromJson(data) as T;
    }
    if (t == _itj5zk3r.WeighedReasonView) {
      return _itj5zk3r.WeighedReasonView.fromJson(data) as T;
    }
    if (t == _ip5o2cwz.DocumentLink) {
      return _ip5o2cwz.DocumentLink.fromJson(data) as T;
    }
    if (t == _iuncjqc9.DocumentLinkView) {
      return _iuncjqc9.DocumentLinkView.fromJson(data) as T;
    }
    if (t == _ircl2kf6.DocumentReading) {
      return _ircl2kf6.DocumentReading.fromJson(data) as T;
    }
    if (t == _inylos9v.DocumentSuggestion) {
      return _inylos9v.DocumentSuggestion.fromJson(data) as T;
    }
    if (t == _i040jp58.InboxReceipt) {
      return _i040jp58.InboxReceipt.fromJson(data) as T;
    }
    if (t == _it5m4ofp.ReceiptAttachment) {
      return _it5m4ofp.ReceiptAttachment.fromJson(data) as T;
    }
    if (t == _iuhpjei8.ReceiptReview) {
      return _iuhpjei8.ReceiptReview.fromJson(data) as T;
    }
    if (t == _iumxv1y0.ReceiptSuggestions) {
      return _iumxv1y0.ReceiptSuggestions.fromJson(data) as T;
    }
    if (t == _ifyspefa.ReceiptSummary) {
      return _ifyspefa.ReceiptSummary.fromJson(data) as T;
    }
    if (t == _ibo9yrww.ReceiptUpload) {
      return _ibo9yrww.ReceiptUpload.fromJson(data) as T;
    }
    if (t == _i9is7zb8.RecurringTransaction) {
      return _i9is7zb8.RecurringTransaction.fromJson(data) as T;
    }
    if (t == _i9t71w04.CryptoBreakdownGrouping) {
      return _i9t71w04.CryptoBreakdownGrouping.fromJson(data) as T;
    }
    if (t == _id3mj5jh.CryptoBreakdownRow) {
      return _id3mj5jh.CryptoBreakdownRow.fromJson(data) as T;
    }
    if (t == _ivz6et46.CryptoBreakdownView) {
      return _ivz6et46.CryptoBreakdownView.fromJson(data) as T;
    }
    if (t == _ieg4kkwo.NetWorthAccountRow) {
      return _ieg4kkwo.NetWorthAccountRow.fromJson(data) as T;
    }
    if (t == _if6ke1e2.NetWorthCurrencyRow) {
      return _if6ke1e2.NetWorthCurrencyRow.fromJson(data) as T;
    }
    if (t == _i2p47r1m.NetWorthEntityRow) {
      return _i2p47r1m.NetWorthEntityRow.fromJson(data) as T;
    }
    if (t == _iiyi1fdi.NetWorthGranularity) {
      return _iiyi1fdi.NetWorthGranularity.fromJson(data) as T;
    }
    if (t == _izpykydm.NetWorthHistoryView) {
      return _izpykydm.NetWorthHistoryView.fromJson(data) as T;
    }
    if (t == _ihwosu5p.NetWorthPoint) {
      return _ihwosu5p.NetWorthPoint.fromJson(data) as T;
    }
    if (t == _idk5va87.NetWorthView) {
      return _idk5va87.NetWorthView.fromJson(data) as T;
    }
    if (t == _ijpgwwdu.ReportGrouping) {
      return _ijpgwwdu.ReportGrouping.fromJson(data) as T;
    }
    if (t == _ikppksh7.SpendingRow) {
      return _ikppksh7.SpendingRow.fromJson(data) as T;
    }
    if (t == _i99f9doz.UserSettings) {
      return _i99f9doz.UserSettings.fromJson(data) as T;
    }
    if (t == _ic4zfx3b.TaxBandSliceView) {
      return _ic4zfx3b.TaxBandSliceView.fromJson(data) as T;
    }
    if (t == _iv5oayw3.TaxCategoryView) {
      return _iv5oayw3.TaxCategoryView.fromJson(data) as T;
    }
    if (t == _i63eatye.TaxDeadlineView) {
      return _i63eatye.TaxDeadlineView.fromJson(data) as T;
    }
    if (t == _ixm9q9lk.TaxFigureView) {
      return _ixm9q9lk.TaxFigureView.fromJson(data) as T;
    }
    if (t == _ivss6b81.TaxLiabilityView) {
      return _ivss6b81.TaxLiabilityView.fromJson(data) as T;
    }
    if (t == _iuft4v7q.TaxOpportunityView) {
      return _iuft4v7q.TaxOpportunityView.fromJson(data) as T;
    }
    if (t == _i20z9jax.TaxProfileRecord) {
      return _i20z9jax.TaxProfileRecord.fromJson(data) as T;
    }
    if (t == _i6llsezf.TaxReportLineView) {
      return _i6llsezf.TaxReportLineView.fromJson(data) as T;
    }
    if (t == _inb54q20.TaxReportView) {
      return _inb54q20.TaxReportView.fromJson(data) as T;
    }
    if (t == _i97pej5a.TaxRuleCaveatView) {
      return _i97pej5a.TaxRuleCaveatView.fromJson(data) as T;
    }
    if (t == _ilbx4erh.TaxSummaryCategoryTotalView) {
      return _ilbx4erh.TaxSummaryCategoryTotalView.fromJson(data) as T;
    }
    if (t == _iok5qj2e.TaxSummaryFxNoteView) {
      return _iok5qj2e.TaxSummaryFxNoteView.fromJson(data) as T;
    }
    if (t == _it9yyajv.TaxSummarySalesTaxQuarterView) {
      return _it9yyajv.TaxSummarySalesTaxQuarterView.fromJson(data) as T;
    }
    if (t == _iabhnw50.TaxSummarySalesTaxRateView) {
      return _iabhnw50.TaxSummarySalesTaxRateView.fromJson(data) as T;
    }
    if (t == _i5jsilqj.TaxSummaryView) {
      return _i5jsilqj.TaxSummaryView.fromJson(data) as T;
    }
    if (t == _ij9k0z9z.TaxSummaryWalletView) {
      return _ij9k0z9z.TaxSummaryWalletView.fromJson(data) as T;
    }
    if (t == _i6dj6ji0.TransactionRule) {
      return _i6dj6ji0.TransactionRule.fromJson(data) as T;
    }
    if (t == _ibzcfs2k.ImportResult) {
      return _ibzcfs2k.ImportResult.fromJson(data) as T;
    }
    if (t == _isp6bezg.ImportRow) {
      return _isp6bezg.ImportRow.fromJson(data) as T;
    }
    if (t == _igokbqfh.ReconcileResult) {
      return _igokbqfh.ReconcileResult.fromJson(data) as T;
    }
    if (t == _iqhl4hru.Transaction) {
      return _iqhl4hru.Transaction.fromJson(data) as T;
    }
    if (t == _i4fvctax.TransactionFlag) {
      return _i4fvctax.TransactionFlag.fromJson(data) as T;
    }
    if (t == _ipd1rac6.TransactionInput) {
      return _ipd1rac6.TransactionInput.fromJson(data) as T;
    }
    if (t == _ioneruif.TransactionKind) {
      return _ioneruif.TransactionKind.fromJson(data) as T;
    }
    if (t == _ipio7ws3.TransactionLine) {
      return _ipio7ws3.TransactionLine.fromJson(data) as T;
    }
    if (t == _imsv7m6w.TransactionLineInput) {
      return _imsv7m6w.TransactionLineInput.fromJson(data) as T;
    }
    if (t == _i7f3q91r.TransactionPage) {
      return _i7f3q91r.TransactionPage.fromJson(data) as T;
    }
    if (t == _ioinkgwn.TransactionQuery) {
      return _ioinkgwn.TransactionQuery.fromJson(data) as T;
    }
    if (t == _i3rynkdl.TransactionStatus) {
      return _i3rynkdl.TransactionStatus.fromJson(data) as T;
    }
    if (t == _ilixdhed.TransactionView) {
      return _ilixdhed.TransactionView.fromJson(data) as T;
    }
    if (t == _ign516jt.Transfer) {
      return _ign516jt.Transfer.fromJson(data) as T;
    }
    if (t == _iah0rmrk.TransferInput) {
      return _iah0rmrk.TransferInput.fromJson(data) as T;
    }
    if (t == _i3n9n3ej.TransferPeerView) {
      return _i3n9n3ej.TransferPeerView.fromJson(data) as T;
    }
    if (t == _iw6q2afx.AssetPrice) {
      return _iw6q2afx.AssetPrice.fromJson(data) as T;
    }
    if (t == _iq0sbxsc.HoldingPosition) {
      return _iq0sbxsc.HoldingPosition.fromJson(data) as T;
    }
    if (t == _i6j30n20.PriceQuality) {
      return _i6j30n20.PriceQuality.fromJson(data) as T;
    }
    if (t == _iu1a5mev.PriceSource) {
      return _iu1a5mev.PriceSource.fromJson(data) as T;
    }
    if (t == _i4uehszw.SpamVerdict) {
      return _i4uehszw.SpamVerdict.fromJson(data) as T;
    }
    if (t == _ilu5i0rn.Wallet) {
      return _ilu5i0rn.Wallet.fromJson(data) as T;
    }
    if (t == _iqqppnaa.WalletHolding) {
      return _iqqppnaa.WalletHolding.fromJson(data) as T;
    }
    if (t == _i73xhbar.WalletNetworkState) {
      return _i73xhbar.WalletNetworkState.fromJson(data) as T;
    }
    if (t == _iuw2colh.WalletPreview) {
      return _iuw2colh.WalletPreview.fromJson(data) as T;
    }
    if (t == _icbqx9y3.WalletPreviewNetwork) {
      return _icbqx9y3.WalletPreviewNetwork.fromJson(data) as T;
    }
    if (t == _iq3dotek.WalletPreviewRateWindow) {
      return _iq3dotek.WalletPreviewRateWindow.fromJson(data) as T;
    }
    if (t == _ipdq2p58.WalletSyncResult) {
      return _ipdq2p58.WalletSyncResult.fromJson(data) as T;
    }
    if (t == _ivsmsmw6.WalletTaxYearSummary) {
      return _ivsmsmw6.WalletTaxYearSummary.fromJson(data) as T;
    }
    if (t == _i6m1jx15.WalletTransaction) {
      return _i6m1jx15.WalletTransaction.fromJson(data) as T;
    }
    if (t == _is.getType<_iz2jf14v.Account?>()) {
      return (data != null ? _iz2jf14v.Account.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i53yl4yp.AccountBalancesView?>()) {
      return (data != null
              ? _i53yl4yp.AccountBalancesView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i87oqvv1.AccountValuation?>()) {
      return (data != null ? _i87oqvv1.AccountValuation.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ig9cy6ku.ValuationSource?>()) {
      return (data != null ? _ig9cy6ku.ValuationSource.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i8g2gx4m.AgentCitation?>()) {
      return (data != null ? _i8g2gx4m.AgentCitation.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_isfmgqgu.AgentConversation?>()) {
      return (data != null ? _isfmgqgu.AgentConversation.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i769eo9u.AgentEvent?>()) {
      return (data != null ? _i769eo9u.AgentEvent.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iyhb15ax.AgentEventKind?>()) {
      return (data != null ? _iyhb15ax.AgentEventKind.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_inwxyid7.AgentMessage?>()) {
      return (data != null ? _inwxyid7.AgentMessage.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iy2njbiw.AgentMessageRole?>()) {
      return (data != null ? _iy2njbiw.AgentMessageRole.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iqh65hzq.AgentProposal?>()) {
      return (data != null ? _iqh65hzq.AgentProposal.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_idxyy01n.AgentProposalKind?>()) {
      return (data != null ? _idxyy01n.AgentProposalKind.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iksk16ej.AgentProposalStatus?>()) {
      return (data != null
              ? _iksk16ej.AgentProposalStatus.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ic667156.AgentProvider?>()) {
      return (data != null ? _ic667156.AgentProvider.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ipqgbdtd.AgentProviderSettings?>()) {
      return (data != null
              ? _ipqgbdtd.AgentProviderSettings.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i0760q1h.AgentProviderSettingsView?>()) {
      return (data != null
              ? _i0760q1h.AgentProviderSettingsView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i4sa9v23.AgentUsagePurpose?>()) {
      return (data != null ? _i4sa9v23.AgentUsagePurpose.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_igo4k2bu.AgentUsageRecord?>()) {
      return (data != null ? _igo4k2bu.AgentUsageRecord.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ivok33cy.AgentUsageReservation?>()) {
      return (data != null
              ? _ivok33cy.AgentUsageReservation.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iw3znqik.AgentUsageReservationState?>()) {
      return (data != null
              ? _iw3znqik.AgentUsageReservationState.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ipqjijih.AgentUsageView?>()) {
      return (data != null ? _ipqjijih.AgentUsageView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i8betnj7.AgentAccessToken?>()) {
      return (data != null ? _i8betnj7.AgentAccessToken.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iis6jewo.AgentAccessTokenCreated?>()) {
      return (data != null
              ? _iis6jewo.AgentAccessTokenCreated.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i4mcrc97.AgentAccessTokenView?>()) {
      return (data != null
              ? _i4mcrc97.AgentAccessTokenView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ijwp5oh1.AgentAccessLevel?>()) {
      return (data != null ? _ijwp5oh1.AgentAccessLevel.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iv8rgh56.AgentConnectionView?>()) {
      return (data != null
              ? _iv8rgh56.AgentConnectionView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iqz7b7iz.AgentOAuthClient?>()) {
      return (data != null ? _iqz7b7iz.AgentOAuthClient.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iuu4nkml.AgentOAuthConsentView?>()) {
      return (data != null
              ? _iuu4nkml.AgentOAuthConsentView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ij3qsi27.AgentOAuthDecision?>()) {
      return (data != null ? _ij3qsi27.AgentOAuthDecision.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ics6i9qq.AgentOAuthGrant?>()) {
      return (data != null ? _ics6i9qq.AgentOAuthGrant.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i0r4x05k.AgentOAuthRegistration?>()) {
      return (data != null
              ? _i0r4x05k.AgentOAuthRegistration.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ijin0210.AgentOAuthRequest?>()) {
      return (data != null ? _ijin0210.AgentOAuthRequest.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iufeehk4.AgentView?>()) {
      return (data != null ? _iufeehk4.AgentView.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i09068cv.AgentViewDocument?>()) {
      return (data != null ? _i09068cv.AgentViewDocument.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iqje9mi5.AuditAction?>()) {
      return (data != null ? _iqje9mi5.AuditAction.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ijhj7cd7.AuditEvent?>()) {
      return (data != null ? _ijhj7cd7.AuditEvent.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i2sn5a56.AuditSubject?>()) {
      return (data != null ? _i2sn5a56.AuditSubject.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iq2w1sa5.Entitlement?>()) {
      return (data != null ? _iq2w1sa5.Entitlement.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ipnf4x0i.EntitlementSource?>()) {
      return (data != null ? _ipnf4x0i.EntitlementSource.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_imqwzx9j.EntitlementStatus?>()) {
      return (data != null ? _imqwzx9j.EntitlementStatus.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iw7l0hzr.SolanaBillingChallenge?>()) {
      return (data != null
              ? _iw7l0hzr.SolanaBillingChallenge.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iwxkomal.SolanaPlanView?>()) {
      return (data != null ? _iwxkomal.SolanaPlanView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_in1nt6tx.StripeCustomer?>()) {
      return (data != null ? _in1nt6tx.StripeCustomer.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iouaddet.AllocationInput?>()) {
      return (data != null ? _iouaddet.AllocationInput.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ixyov90t.BudgetMonthSummary?>()) {
      return (data != null ? _ixyov90t.BudgetMonthSummary.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ihanl5km.BudgetMonthView?>()) {
      return (data != null ? _ihanl5km.BudgetMonthView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ii8h2sft.EnvelopeMonthView?>()) {
      return (data != null ? _ii8h2sft.EnvelopeMonthView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i01fne9j.BudgetTemplate?>()) {
      return (data != null ? _i01fne9j.BudgetTemplate.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iagnrffn.BudgetTemplateLine?>()) {
      return (data != null ? _iagnrffn.BudgetTemplateLine.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iwxpkdmg.Category?>()) {
      return (data != null ? _iwxpkdmg.Category.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i4zfq652.Confidence?>()) {
      return (data != null ? _i4zfq652.Confidence.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iynfhhr3.SyncStatus?>()) {
      return (data != null ? _iynfhhr3.SyncStatus.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ifkkj8i4.DataImport?>()) {
      return (data != null ? _ifkkj8i4.DataImport.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ioc0mxum.DataImportAccountView?>()) {
      return (data != null
              ? _ioc0mxum.DataImportAccountView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ilr4dxr8.DataImportBlob?>()) {
      return (data != null ? _ilr4dxr8.DataImportBlob.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ivweouxc.DataImportLink?>()) {
      return (data != null ? _ivweouxc.DataImportLink.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iwmwzzqo.DataImportNote?>()) {
      return (data != null ? _iwmwzzqo.DataImportNote.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iyla2pog.DataImportProgress?>()) {
      return (data != null ? _iyla2pog.DataImportProgress.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_in514vlh.DataImportSource?>()) {
      return (data != null ? _in514vlh.DataImportSource.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i7poheen.DataImportStatus?>()) {
      return (data != null ? _i7poheen.DataImportStatus.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iilszce7.DataImportSummary?>()) {
      return (data != null ? _iilszce7.DataImportSummary.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i0pgdgto.YnabPlanChoice?>()) {
      return (data != null ? _i0pgdgto.YnabPlanChoice.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i8zowsb0.YnabPlanList?>()) {
      return (data != null ? _i8zowsb0.YnabPlanList.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i03vgs6n.ChangeScope?>()) {
      return (data != null ? _i03vgs6n.ChangeScope.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iamyw1yn.Entity?>()) {
      return (data != null ? _iamyw1yn.Entity.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_is12mxpv.EntityChangedEvent?>()) {
      return (data != null ? _is12mxpv.EntityChangedEvent.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ihqn2h4c.EntitySummaryView?>()) {
      return (data != null ? _ihqn2h4c.EntitySummaryView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ifl4yivq.EnvelopeGoal?>()) {
      return (data != null ? _ifl4yivq.EnvelopeGoal.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i61aeoqs.EnvelopeGoalKind?>()) {
      return (data != null ? _i61aeoqs.EnvelopeGoalKind.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ikt21dfw.Envelope?>()) {
      return (data != null ? _ikt21dfw.Envelope.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iozei2bz.AgentAllowanceExhaustedException?>()) {
      return (data != null
              ? _iozei2bz.AgentAllowanceExhaustedException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iurccglg.AgentProviderException?>()) {
      return (data != null
              ? _iurccglg.AgentProviderException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i6p28blo.AgentProviderUnavailableException?>()) {
      return (data != null
              ? _i6p28blo.AgentProviderUnavailableException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_io2kod1y.AuthenticationRequiredException?>()) {
      return (data != null
              ? _io2kod1y.AuthenticationRequiredException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i9zkhl6f.BillingProviderException?>()) {
      return (data != null
              ? _i9zkhl6f.BillingProviderException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i5kq7itn.BillingRailUnavailableException?>()) {
      return (data != null
              ? _i5kq7itn.BillingRailUnavailableException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ik3lny6q.EntitlementRequiredException?>()) {
      return (data != null
              ? _ik3lny6q.EntitlementRequiredException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iha6yc5u.ForbiddenException?>()) {
      return (data != null ? _iha6yc5u.ForbiddenException.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_if5umnl3.FxRateUnavailableException?>()) {
      return (data != null
              ? _if5umnl3.FxRateUnavailableException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i2i3p91c.JournalDraftChangedException?>()) {
      return (data != null
              ? _i2i3p91c.JournalDraftChangedException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_izob2ctl.NotFoundException?>()) {
      return (data != null ? _izob2ctl.NotFoundException.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i4yu9vcq.TaxRulesUnavailableException?>()) {
      return (data != null
              ? _i4yu9vcq.TaxRulesUnavailableException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_igpdbyom.ValidationException?>()) {
      return (data != null
              ? _igpdbyom.ValidationException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i4nmh6wd.WalletPreviewRateLimitedException?>()) {
      return (data != null
              ? _i4nmh6wd.WalletPreviewRateLimitedException.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iuflqeka.FxBackfillFutureCallFetchModel?>()) {
      return (data != null
              ? _iuflqeka.FxBackfillFutureCallFetchModel.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i8cxakqz.FxLatestSnapshot?>()) {
      return (data != null ? _i8cxakqz.FxLatestSnapshot.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ifsg8hc8.FxProvider?>()) {
      return (data != null ? _ifsg8hc8.FxProvider.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i8bj7347.FxQuoteView?>()) {
      return (data != null ? _i8bj7347.FxQuoteView.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i46rvf1t.FxRate?>()) {
      return (data != null ? _i46rvf1t.FxRate.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i15udi7x.FxRateQuote?>()) {
      return (data != null ? _i15udi7x.FxRateQuote.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_idawswl5.GoalAdjustmentView?>()) {
      return (data != null ? _idawswl5.GoalAdjustmentView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ilbew294.GoalIllustrationView?>()) {
      return (data != null
              ? _ilbew294.GoalIllustrationView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iyudl84j.GoalInputView?>()) {
      return (data != null ? _iyudl84j.GoalInputView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iwzo9jpi.GoalPlanRequest?>()) {
      return (data != null ? _iwzo9jpi.GoalPlanRequest.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ijwnnn4s.GoalPlanView?>()) {
      return (data != null ? _ijwnnn4s.GoalPlanView.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iekkgp9q.GoalSourceView?>()) {
      return (data != null ? _iekkgp9q.GoalSourceView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ikln8egz.GoalStartView?>()) {
      return (data != null ? _ikln8egz.GoalStartView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ifxkkcvq.GoalSuggestionView?>()) {
      return (data != null ? _ifxkkcvq.GoalSuggestionView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_in12f4ex.GoalTemplateView?>()) {
      return (data != null ? _in12f4ex.GoalTemplateView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ii4xxxef.IncomeIdeaView?>()) {
      return (data != null ? _ii4xxxef.IncomeIdeaView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iinxg4w7.IncomeIdeasView?>()) {
      return (data != null ? _iinxg4w7.IncomeIdeasView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i629rbc4.LifeGoal?>()) {
      return (data != null ? _i629rbc4.LifeGoal.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_igjfd3zu.LifeGoalKind?>()) {
      return (data != null ? _igjfd3zu.LifeGoalKind.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i2pfdkbh.LifeGoalView?>()) {
      return (data != null ? _i2pfdkbh.LifeGoalView.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i2mb1wlt.PayBenchmarkView?>()) {
      return (data != null ? _i2mb1wlt.PayBenchmarkView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i1zxd9tk.SpendingQuestionView?>()) {
      return (data != null
              ? _i1zxd9tk.SpendingQuestionView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ij92xyhg.BigCostOutcomeView?>()) {
      return (data != null ? _ij92xyhg.BigCostOutcomeView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_idiirwo5.ImagineChangeKind?>()) {
      return (data != null ? _idiirwo5.ImagineChangeKind.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ib3d4r3h.ImagineChoiceView?>()) {
      return (data != null ? _ib3d4r3h.ImagineChoiceView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iuz810ds.ImagineIdeaView?>()) {
      return (data != null ? _iuz810ds.ImagineIdeaView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ihuj3vhi.ImagineInputView?>()) {
      return (data != null ? _ihuj3vhi.ImagineInputView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i09en1d1.ImagineRequest?>()) {
      return (data != null ? _i09en1d1.ImagineRequest.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iyhanjym.ImagineSourceView?>()) {
      return (data != null ? _iyhanjym.ImagineSourceView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i4xkrujn.ImagineStartView?>()) {
      return (data != null ? _i4xkrujn.ImagineStartView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i8mm9rke.ImagineWorkKind?>()) {
      return (data != null ? _i8mm9rke.ImagineWorkKind.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_il7d0tzo.ImaginedBudgetLineView?>()) {
      return (data != null
              ? _il7d0tzo.ImaginedBudgetLineView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_izov5ds2.ImaginedChangeInput?>()) {
      return (data != null
              ? _izov5ds2.ImaginedChangeInput.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i4nrenbm.ImaginedFutureView?>()) {
      return (data != null ? _i4nrenbm.ImaginedFutureView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iq8v6nbp.ImaginedScenario?>()) {
      return (data != null ? _iq8v6nbp.ImaginedScenario.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ieh0yveh.ImaginedYearView?>()) {
      return (data != null ? _ieh0yveh.ImaginedYearView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ird5tc3p.TakeHomeLineView?>()) {
      return (data != null ? _ird5tc3p.TakeHomeLineView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ivnlubr4.TakeHomeView?>()) {
      return (data != null ? _ivnlubr4.TakeHomeView.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ikgmcjq7.Institution?>()) {
      return (data != null ? _ikgmcjq7.Institution.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iclizrec.InstitutionLocation?>()) {
      return (data != null
              ? _iclizrec.InstitutionLocation.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_irktx9wy.Contact?>()) {
      return (data != null ? _irktx9wy.Contact.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ieo52hxk.ContactInput?>()) {
      return (data != null ? _ieo52hxk.ContactInput.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i90qtcko.ExpectedInvoiceIncomeView?>()) {
      return (data != null
              ? _i90qtcko.ExpectedInvoiceIncomeView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ito1mt8v.Invoice?>()) {
      return (data != null ? _ito1mt8v.Invoice.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iboc36sz.InvoiceCurrencyTotalView?>()) {
      return (data != null
              ? _iboc36sz.InvoiceCurrencyTotalView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_icczakah.InvoiceDelivery?>()) {
      return (data != null ? _icczakah.InvoiceDelivery.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iuovx7io.InvoiceDeliveryKind?>()) {
      return (data != null
              ? _iuovx7io.InvoiceDeliveryKind.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ifje9e7g.InvoiceDisplayState?>()) {
      return (data != null
              ? _ifje9e7g.InvoiceDisplayState.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ifpoms2i.InvoiceDraftInput?>()) {
      return (data != null ? _ifpoms2i.InvoiceDraftInput.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ip0bsqst.InvoiceLine?>()) {
      return (data != null ? _ip0bsqst.InvoiceLine.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i0iogayq.InvoiceLineInput?>()) {
      return (data != null ? _i0iogayq.InvoiceLineInput.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iiutgdz3.InvoiceLineTaxKind?>()) {
      return (data != null ? _iiutgdz3.InvoiceLineTaxKind.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ihl8cxh6.InvoiceListItem?>()) {
      return (data != null ? _ihl8cxh6.InvoiceListItem.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_izc8j32w.InvoiceListView?>()) {
      return (data != null ? _izc8j32w.InvoiceListView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_inch4yaj.InvoicePayment?>()) {
      return (data != null ? _inch4yaj.InvoicePayment.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iuf7ady8.InvoiceProfile?>()) {
      return (data != null ? _iuf7ady8.InvoiceProfile.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i4ohtbm3.InvoiceProfileInput?>()) {
      return (data != null
              ? _i4ohtbm3.InvoiceProfileInput.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ieagfwzz.InvoiceProfileView?>()) {
      return (data != null ? _ieagfwzz.InvoiceProfileView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iis47blz.InvoiceSource?>()) {
      return (data != null ? _iis47blz.InvoiceSource.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_it9d6hm1.InvoiceStatus?>()) {
      return (data != null ? _it9d6hm1.InvoiceStatus.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ixlwp6px.InvoiceTaxRoundingMethod?>()) {
      return (data != null
              ? _ixlwp6px.InvoiceTaxRoundingMethod.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_isoresp1.InvoiceTaxSummaryView?>()) {
      return (data != null
              ? _isoresp1.InvoiceTaxSummaryView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ijzylexe.InvoiceView?>()) {
      return (data != null ? _ijzylexe.InvoiceView.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iqqjzj2w.Journal?>()) {
      return (data != null ? _iqqjzj2w.Journal.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ir2x9nup.JournalDraftConfirmation?>()) {
      return (data != null
              ? _ir2x9nup.JournalDraftConfirmation.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i6l0fo54.JournalLine?>()) {
      return (data != null ? _i6l0fo54.JournalLine.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_id7zp91q.JournalLineInput?>()) {
      return (data != null ? _id7zp91q.JournalLineInput.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ivazbnnp.LedgerAccount?>()) {
      return (data != null ? _ivazbnnp.LedgerAccount.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i7t4btg4.LedgerPeriodLock?>()) {
      return (data != null ? _i7t4btg4.LedgerPeriodLock.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i5gsx3ds.TrialBalanceRowView?>()) {
      return (data != null
              ? _i5gsx3ds.TrialBalanceRowView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i7q128aw.TrialBalanceView?>()) {
      return (data != null ? _i7q128aw.TrialBalanceView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_it063edt.EntityInvite?>()) {
      return (data != null ? _it063edt.EntityInvite.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i8sv94iu.EntityInviteCreated?>()) {
      return (data != null
              ? _i8sv94iu.EntityInviteCreated.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_irsb8bau.EntityInvitePreview?>()) {
      return (data != null
              ? _irsb8bau.EntityInvitePreview.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i4ixpnmw.EntityInviteView?>()) {
      return (data != null ? _i4ixpnmw.EntityInviteView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i13bpocy.EntityMember?>()) {
      return (data != null ? _i13bpocy.EntityMember.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iiz42416.EntityMemberView?>()) {
      return (data != null ? _iiz42416.EntityMemberView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iu532oub.EntityRole?>()) {
      return (data != null ? _iu532oub.EntityRole.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_igdgld5u.MonthlyAllocation?>()) {
      return (data != null ? _igdgld5u.MonthlyAllocation.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_itjvsy9x.FineReviewCurrencyView?>()) {
      return (data != null
              ? _itjvsy9x.FineReviewCurrencyView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iyx840oh.FineReviewLineView?>()) {
      return (data != null ? _iyx840oh.FineReviewLineView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_imxwk3jt.FineReviewView?>()) {
      return (data != null ? _imxwk3jt.FineReviewView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_is7ha23q.Notice?>()) {
      return (data != null ? _is7ha23q.Notice.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i96lg6oj.NoticeDraft?>()) {
      return (data != null ? _i96lg6oj.NoticeDraft.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ignezpci.Payee?>()) {
      return (data != null ? _ignezpci.Payee.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i1vmvtrm.PlaidConnection?>()) {
      return (data != null ? _i1vmvtrm.PlaidConnection.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ikix5u8n.PrivateAiStatus?>()) {
      return (data != null ? _ikix5u8n.PrivateAiStatus.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i1bis6rt.PrivateGuide?>()) {
      return (data != null ? _i1bis6rt.PrivateGuide.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_izdveuq1.ProjectDraft?>()) {
      return (data != null ? _izdveuq1.ProjectDraft.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iihbx3e0.PurchaseDecision?>()) {
      return (data != null ? _iihbx3e0.PurchaseDecision.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_is2plg7u.PurchaseReference?>()) {
      return (data != null ? _is2plg7u.PurchaseReference.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i4nn7aei.CarFinanceType?>()) {
      return (data != null ? _i4nn7aei.CarFinanceType.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_izfz06qu.CarOptionInput?>()) {
      return (data != null ? _izfz06qu.CarOptionInput.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_icz5q7ga.CarOptionView?>()) {
      return (data != null ? _icz5q7ga.CarOptionView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i5ydv691.CarPlanRequest?>()) {
      return (data != null ? _i5ydv691.CarPlanRequest.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_il3cvcn4.CarPlanView?>()) {
      return (data != null ? _il3cvcn4.CarPlanView.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ixabveh2.EquityPointView?>()) {
      return (data != null ? _ixabveh2.EquityPointView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i979ko1h.GrowthCaseView?>()) {
      return (data != null ? _i979ko1h.GrowthCaseView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ioqywhyt.HomeBuyerType?>()) {
      return (data != null ? _ioqywhyt.HomeBuyerType.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i78n6aiq.HomePlanRequest?>()) {
      return (data != null ? _i78n6aiq.HomePlanRequest.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ij05ws5f.HomePlanView?>()) {
      return (data != null ? _ij05ws5f.HomePlanView.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i8gtg4qz.HousePriceTrendView?>()) {
      return (data != null
              ? _i8gtg4qz.HousePriceTrendView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iwqk2tdt.LifePreference?>()) {
      return (data != null ? _iwqk2tdt.LifePreference.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i5peq1ex.LifePreferenceTopic?>()) {
      return (data != null
              ? _i5peq1ex.LifePreferenceTopic.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iz099vkq.MortgageRepayment?>()) {
      return (data != null ? _iz099vkq.MortgageRepayment.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_imjs2tlg.PlanCheckView?>()) {
      return (data != null ? _imjs2tlg.PlanCheckView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_icofyg6a.PlanCutView?>()) {
      return (data != null ? _icofyg6a.PlanCutView.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i5ormlco.PlanMonthView?>()) {
      return (data != null ? _i5ormlco.PlanMonthView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iyfyb9wr.PlanSourceView?>()) {
      return (data != null ? _iyfyb9wr.PlanSourceView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i30oj5nz.PurchaseReasonInput?>()) {
      return (data != null
              ? _i30oj5nz.PurchaseReasonInput.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ii8b7mab.PurchaseWhatIfView?>()) {
      return (data != null ? _ii8b7mab.PurchaseWhatIfView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iejetk6y.RentBuyPointView?>()) {
      return (data != null ? _iejetk6y.RentBuyPointView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_itj5zk3r.WeighedReasonView?>()) {
      return (data != null ? _itj5zk3r.WeighedReasonView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ip5o2cwz.DocumentLink?>()) {
      return (data != null ? _ip5o2cwz.DocumentLink.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iuncjqc9.DocumentLinkView?>()) {
      return (data != null ? _iuncjqc9.DocumentLinkView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ircl2kf6.DocumentReading?>()) {
      return (data != null ? _ircl2kf6.DocumentReading.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_inylos9v.DocumentSuggestion?>()) {
      return (data != null ? _inylos9v.DocumentSuggestion.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i040jp58.InboxReceipt?>()) {
      return (data != null ? _i040jp58.InboxReceipt.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_it5m4ofp.ReceiptAttachment?>()) {
      return (data != null ? _it5m4ofp.ReceiptAttachment.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iuhpjei8.ReceiptReview?>()) {
      return (data != null ? _iuhpjei8.ReceiptReview.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iumxv1y0.ReceiptSuggestions?>()) {
      return (data != null ? _iumxv1y0.ReceiptSuggestions.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ifyspefa.ReceiptSummary?>()) {
      return (data != null ? _ifyspefa.ReceiptSummary.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ibo9yrww.ReceiptUpload?>()) {
      return (data != null ? _ibo9yrww.ReceiptUpload.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i9is7zb8.RecurringTransaction?>()) {
      return (data != null
              ? _i9is7zb8.RecurringTransaction.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i9t71w04.CryptoBreakdownGrouping?>()) {
      return (data != null
              ? _i9t71w04.CryptoBreakdownGrouping.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_id3mj5jh.CryptoBreakdownRow?>()) {
      return (data != null ? _id3mj5jh.CryptoBreakdownRow.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ivz6et46.CryptoBreakdownView?>()) {
      return (data != null
              ? _ivz6et46.CryptoBreakdownView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ieg4kkwo.NetWorthAccountRow?>()) {
      return (data != null ? _ieg4kkwo.NetWorthAccountRow.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_if6ke1e2.NetWorthCurrencyRow?>()) {
      return (data != null
              ? _if6ke1e2.NetWorthCurrencyRow.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i2p47r1m.NetWorthEntityRow?>()) {
      return (data != null ? _i2p47r1m.NetWorthEntityRow.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iiyi1fdi.NetWorthGranularity?>()) {
      return (data != null
              ? _iiyi1fdi.NetWorthGranularity.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_izpykydm.NetWorthHistoryView?>()) {
      return (data != null
              ? _izpykydm.NetWorthHistoryView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ihwosu5p.NetWorthPoint?>()) {
      return (data != null ? _ihwosu5p.NetWorthPoint.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_idk5va87.NetWorthView?>()) {
      return (data != null ? _idk5va87.NetWorthView.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ijpgwwdu.ReportGrouping?>()) {
      return (data != null ? _ijpgwwdu.ReportGrouping.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ikppksh7.SpendingRow?>()) {
      return (data != null ? _ikppksh7.SpendingRow.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i99f9doz.UserSettings?>()) {
      return (data != null ? _i99f9doz.UserSettings.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ic4zfx3b.TaxBandSliceView?>()) {
      return (data != null ? _ic4zfx3b.TaxBandSliceView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iv5oayw3.TaxCategoryView?>()) {
      return (data != null ? _iv5oayw3.TaxCategoryView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i63eatye.TaxDeadlineView?>()) {
      return (data != null ? _i63eatye.TaxDeadlineView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ixm9q9lk.TaxFigureView?>()) {
      return (data != null ? _ixm9q9lk.TaxFigureView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ivss6b81.TaxLiabilityView?>()) {
      return (data != null ? _ivss6b81.TaxLiabilityView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iuft4v7q.TaxOpportunityView?>()) {
      return (data != null ? _iuft4v7q.TaxOpportunityView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i20z9jax.TaxProfileRecord?>()) {
      return (data != null ? _i20z9jax.TaxProfileRecord.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i6llsezf.TaxReportLineView?>()) {
      return (data != null ? _i6llsezf.TaxReportLineView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_inb54q20.TaxReportView?>()) {
      return (data != null ? _inb54q20.TaxReportView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i97pej5a.TaxRuleCaveatView?>()) {
      return (data != null ? _i97pej5a.TaxRuleCaveatView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ilbx4erh.TaxSummaryCategoryTotalView?>()) {
      return (data != null
              ? _ilbx4erh.TaxSummaryCategoryTotalView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iok5qj2e.TaxSummaryFxNoteView?>()) {
      return (data != null
              ? _iok5qj2e.TaxSummaryFxNoteView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_it9yyajv.TaxSummarySalesTaxQuarterView?>()) {
      return (data != null
              ? _it9yyajv.TaxSummarySalesTaxQuarterView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iabhnw50.TaxSummarySalesTaxRateView?>()) {
      return (data != null
              ? _iabhnw50.TaxSummarySalesTaxRateView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i5jsilqj.TaxSummaryView?>()) {
      return (data != null ? _i5jsilqj.TaxSummaryView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ij9k0z9z.TaxSummaryWalletView?>()) {
      return (data != null
              ? _ij9k0z9z.TaxSummaryWalletView.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i6dj6ji0.TransactionRule?>()) {
      return (data != null ? _i6dj6ji0.TransactionRule.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ibzcfs2k.ImportResult?>()) {
      return (data != null ? _ibzcfs2k.ImportResult.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_isp6bezg.ImportRow?>()) {
      return (data != null ? _isp6bezg.ImportRow.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_igokbqfh.ReconcileResult?>()) {
      return (data != null ? _igokbqfh.ReconcileResult.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iqhl4hru.Transaction?>()) {
      return (data != null ? _iqhl4hru.Transaction.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i4fvctax.TransactionFlag?>()) {
      return (data != null ? _i4fvctax.TransactionFlag.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ipd1rac6.TransactionInput?>()) {
      return (data != null ? _ipd1rac6.TransactionInput.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ioneruif.TransactionKind?>()) {
      return (data != null ? _ioneruif.TransactionKind.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ipio7ws3.TransactionLine?>()) {
      return (data != null ? _ipio7ws3.TransactionLine.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_imsv7m6w.TransactionLineInput?>()) {
      return (data != null
              ? _imsv7m6w.TransactionLineInput.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i7f3q91r.TransactionPage?>()) {
      return (data != null ? _i7f3q91r.TransactionPage.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ioinkgwn.TransactionQuery?>()) {
      return (data != null ? _ioinkgwn.TransactionQuery.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i3rynkdl.TransactionStatus?>()) {
      return (data != null ? _i3rynkdl.TransactionStatus.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ilixdhed.TransactionView?>()) {
      return (data != null ? _ilixdhed.TransactionView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ign516jt.Transfer?>()) {
      return (data != null ? _ign516jt.Transfer.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iah0rmrk.TransferInput?>()) {
      return (data != null ? _iah0rmrk.TransferInput.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i3n9n3ej.TransferPeerView?>()) {
      return (data != null ? _i3n9n3ej.TransferPeerView.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iw6q2afx.AssetPrice?>()) {
      return (data != null ? _iw6q2afx.AssetPrice.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iq0sbxsc.HoldingPosition?>()) {
      return (data != null ? _iq0sbxsc.HoldingPosition.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i6j30n20.PriceQuality?>()) {
      return (data != null ? _i6j30n20.PriceQuality.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iu1a5mev.PriceSource?>()) {
      return (data != null ? _iu1a5mev.PriceSource.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_i4uehszw.SpamVerdict?>()) {
      return (data != null ? _i4uehszw.SpamVerdict.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_ilu5i0rn.Wallet?>()) {
      return (data != null ? _ilu5i0rn.Wallet.fromJson(data) : null) as T;
    }
    if (t == _is.getType<_iqqppnaa.WalletHolding?>()) {
      return (data != null ? _iqqppnaa.WalletHolding.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_i73xhbar.WalletNetworkState?>()) {
      return (data != null ? _i73xhbar.WalletNetworkState.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_iuw2colh.WalletPreview?>()) {
      return (data != null ? _iuw2colh.WalletPreview.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_icbqx9y3.WalletPreviewNetwork?>()) {
      return (data != null
              ? _icbqx9y3.WalletPreviewNetwork.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_iq3dotek.WalletPreviewRateWindow?>()) {
      return (data != null
              ? _iq3dotek.WalletPreviewRateWindow.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_ipdq2p58.WalletSyncResult?>()) {
      return (data != null ? _ipdq2p58.WalletSyncResult.fromJson(data) : null)
          as T;
    }
    if (t == _is.getType<_ivsmsmw6.WalletTaxYearSummary?>()) {
      return (data != null
              ? _ivsmsmw6.WalletTaxYearSummary.fromJson(data)
              : null)
          as T;
    }
    if (t == _is.getType<_i6m1jx15.WalletTransaction?>()) {
      return (data != null ? _i6m1jx15.WalletTransaction.fromJson(data) : null)
          as T;
    }
    if (t == List<_i8g2gx4m.AgentCitation>) {
      return (data as List)
              .map((e) => deserialize<_i8g2gx4m.AgentCitation>(e))
              .toList()
          as T;
    }
    if (t == _is.getType<List<_i8g2gx4m.AgentCitation>?>()) {
      return (data != null
              ? (data as List)
                    .map((e) => deserialize<_i8g2gx4m.AgentCitation>(e))
                    .toList()
              : null)
          as T;
    }
    if (t == List<String>) {
      return (data as List).map((e) => deserialize<String>(e)).toList() as T;
    }
    if (t == List<_iwxpkdmg.Category>) {
      return (data as List)
              .map((e) => deserialize<_iwxpkdmg.Category>(e))
              .toList()
          as T;
    }
    if (t == List<_ii8h2sft.EnvelopeMonthView>) {
      return (data as List)
              .map((e) => deserialize<_ii8h2sft.EnvelopeMonthView>(e))
              .toList()
          as T;
    }
    if (t == List<_ioc0mxum.DataImportAccountView>) {
      return (data as List)
              .map((e) => deserialize<_ioc0mxum.DataImportAccountView>(e))
              .toList()
          as T;
    }
    if (t == List<_iwmwzzqo.DataImportNote>) {
      return (data as List)
              .map((e) => deserialize<_iwmwzzqo.DataImportNote>(e))
              .toList()
          as T;
    }
    if (t == List<_i0pgdgto.YnabPlanChoice>) {
      return (data as List)
              .map((e) => deserialize<_i0pgdgto.YnabPlanChoice>(e))
              .toList()
          as T;
    }
    if (t == List<_i15udi7x.FxRateQuote>) {
      return (data as List)
              .map((e) => deserialize<_i15udi7x.FxRateQuote>(e))
              .toList()
          as T;
    }
    if (t == Map<String, int>) {
      return (data as Map).map(
        (k, v) => MapEntry(deserialize<String>(k), deserialize<int>(v)),
      ) as T;
    }
    if (t == List<_idawswl5.GoalAdjustmentView>) {
      return (data as List)
              .map((e) => deserialize<_idawswl5.GoalAdjustmentView>(e))
              .toList()
          as T;
    }
    if (t == List<_ilbew294.GoalIllustrationView>) {
      return (data as List)
              .map((e) => deserialize<_ilbew294.GoalIllustrationView>(e))
              .toList()
          as T;
    }
    if (t == List<_i1zxd9tk.SpendingQuestionView>) {
      return (data as List)
              .map((e) => deserialize<_i1zxd9tk.SpendingQuestionView>(e))
              .toList()
          as T;
    }
    if (t == List<_iekkgp9q.GoalSourceView>) {
      return (data as List)
              .map((e) => deserialize<_iekkgp9q.GoalSourceView>(e))
              .toList()
          as T;
    }
    if (t == List<_in12f4ex.GoalTemplateView>) {
      return (data as List)
              .map((e) => deserialize<_in12f4ex.GoalTemplateView>(e))
              .toList()
          as T;
    }
    if (t == List<_ifxkkcvq.GoalSuggestionView>) {
      return (data as List)
              .map((e) => deserialize<_ifxkkcvq.GoalSuggestionView>(e))
              .toList()
          as T;
    }
    if (t == List<_iyudl84j.GoalInputView>) {
      return (data as List)
              .map((e) => deserialize<_iyudl84j.GoalInputView>(e))
              .toList()
          as T;
    }
    if (t == List<_ii4xxxef.IncomeIdeaView>) {
      return (data as List)
              .map((e) => deserialize<_ii4xxxef.IncomeIdeaView>(e))
              .toList()
          as T;
    }
    if (t == List<_i2mb1wlt.PayBenchmarkView>) {
      return (data as List)
              .map((e) => deserialize<_i2mb1wlt.PayBenchmarkView>(e))
              .toList()
          as T;
    }
    if (t == List<_ihuj3vhi.ImagineInputView>) {
      return (data as List)
              .map((e) => deserialize<_ihuj3vhi.ImagineInputView>(e))
              .toList()
          as T;
    }
    if (t == List<_ib3d4r3h.ImagineChoiceView>) {
      return (data as List)
              .map((e) => deserialize<_ib3d4r3h.ImagineChoiceView>(e))
              .toList()
          as T;
    }
    if (t == List<_izov5ds2.ImaginedChangeInput>) {
      return (data as List)
              .map((e) => deserialize<_izov5ds2.ImaginedChangeInput>(e))
              .toList()
          as T;
    }
    if (t == List<_iuz810ds.ImagineIdeaView>) {
      return (data as List)
              .map((e) => deserialize<_iuz810ds.ImagineIdeaView>(e))
              .toList()
          as T;
    }
    if (t == List<_iyhanjym.ImagineSourceView>) {
      return (data as List)
              .map((e) => deserialize<_iyhanjym.ImagineSourceView>(e))
              .toList()
          as T;
    }
    if (t == List<_il7d0tzo.ImaginedBudgetLineView>) {
      return (data as List)
              .map((e) => deserialize<_il7d0tzo.ImaginedBudgetLineView>(e))
              .toList()
          as T;
    }
    if (t == List<_ieh0yveh.ImaginedYearView>) {
      return (data as List)
              .map((e) => deserialize<_ieh0yveh.ImaginedYearView>(e))
              .toList()
          as T;
    }
    if (t == List<_ij92xyhg.BigCostOutcomeView>) {
      return (data as List)
              .map((e) => deserialize<_ij92xyhg.BigCostOutcomeView>(e))
              .toList()
          as T;
    }
    if (t == List<_ird5tc3p.TakeHomeLineView>) {
      return (data as List)
              .map((e) => deserialize<_ird5tc3p.TakeHomeLineView>(e))
              .toList()
          as T;
    }
    if (t == List<_i0iogayq.InvoiceLineInput>) {
      return (data as List)
              .map((e) => deserialize<_i0iogayq.InvoiceLineInput>(e))
              .toList()
          as T;
    }
    if (t == List<_ihl8cxh6.InvoiceListItem>) {
      return (data as List)
              .map((e) => deserialize<_ihl8cxh6.InvoiceListItem>(e))
              .toList()
          as T;
    }
    if (t == List<_iboc36sz.InvoiceCurrencyTotalView>) {
      return (data as List)
              .map((e) => deserialize<_iboc36sz.InvoiceCurrencyTotalView>(e))
              .toList()
          as T;
    }
    if (t == List<_ip0bsqst.InvoiceLine>) {
      return (data as List)
              .map((e) => deserialize<_ip0bsqst.InvoiceLine>(e))
              .toList()
          as T;
    }
    if (t == List<_inch4yaj.InvoicePayment>) {
      return (data as List)
              .map((e) => deserialize<_inch4yaj.InvoicePayment>(e))
              .toList()
          as T;
    }
    if (t == List<_icczakah.InvoiceDelivery>) {
      return (data as List)
              .map((e) => deserialize<_icczakah.InvoiceDelivery>(e))
              .toList()
          as T;
    }
    if (t == List<_isoresp1.InvoiceTaxSummaryView>) {
      return (data as List)
              .map((e) => deserialize<_isoresp1.InvoiceTaxSummaryView>(e))
              .toList()
          as T;
    }
    if (t == _is.getType<List<String>?>()) {
      return (data != null
              ? (data as List).map((e) => deserialize<String>(e)).toList()
              : null)
          as T;
    }
    if (t == List<_id7zp91q.JournalLineInput>) {
      return (data as List)
              .map((e) => deserialize<_id7zp91q.JournalLineInput>(e))
              .toList()
          as T;
    }
    if (t == List<_i5gsx3ds.TrialBalanceRowView>) {
      return (data as List)
              .map((e) => deserialize<_i5gsx3ds.TrialBalanceRowView>(e))
              .toList()
          as T;
    }
    if (t == List<_iyx840oh.FineReviewLineView>) {
      return (data as List)
              .map((e) => deserialize<_iyx840oh.FineReviewLineView>(e))
              .toList()
          as T;
    }
    if (t == List<_itjvsy9x.FineReviewCurrencyView>) {
      return (data as List)
              .map((e) => deserialize<_itjvsy9x.FineReviewCurrencyView>(e))
              .toList()
          as T;
    }
    if (t == List<_ifz8weqz.NoticeStage>) {
      return (data as List)
              .map((e) => deserialize<_ifz8weqz.NoticeStage>(e))
              .toList()
          as T;
    }
    if (t == List<_ifz8weqz.NoticeDeadline>) {
      return (data as List)
              .map((e) => deserialize<_ifz8weqz.NoticeDeadline>(e))
              .toList()
          as T;
    }
    if (t == List<int>) {
      return (data as List).map((e) => deserialize<int>(e)).toList() as T;
    }
    if (t == List<_izfz06qu.CarOptionInput>) {
      return (data as List)
              .map((e) => deserialize<_izfz06qu.CarOptionInput>(e))
              .toList()
          as T;
    }
    if (t == List<_i30oj5nz.PurchaseReasonInput>) {
      return (data as List)
              .map((e) => deserialize<_i30oj5nz.PurchaseReasonInput>(e))
              .toList()
          as T;
    }
    if (t == _is.getType<List<_i30oj5nz.PurchaseReasonInput>?>()) {
      return (data != null
              ? (data as List)
                    .map((e) => deserialize<_i30oj5nz.PurchaseReasonInput>(e))
                    .toList()
              : null)
          as T;
    }
    if (t == List<_is.UuidValue>) {
      return (data as List).map((e) => deserialize<_is.UuidValue>(e)).toList()
          as T;
    }
    if (t == _is.getType<List<_is.UuidValue>?>()) {
      return (data != null
              ? (data as List)
                    .map((e) => deserialize<_is.UuidValue>(e))
                    .toList()
              : null)
          as T;
    }
    if (t == List<_icz5q7ga.CarOptionView>) {
      return (data as List)
              .map((e) => deserialize<_icz5q7ga.CarOptionView>(e))
              .toList()
          as T;
    }
    if (t == List<_itj5zk3r.WeighedReasonView>) {
      return (data as List)
              .map((e) => deserialize<_itj5zk3r.WeighedReasonView>(e))
              .toList()
          as T;
    }
    if (t == List<_iyfyb9wr.PlanSourceView>) {
      return (data as List)
              .map((e) => deserialize<_iyfyb9wr.PlanSourceView>(e))
              .toList()
          as T;
    }
    if (t == List<_ixabveh2.EquityPointView>) {
      return (data as List)
              .map((e) => deserialize<_ixabveh2.EquityPointView>(e))
              .toList()
          as T;
    }
    if (t == List<_imjs2tlg.PlanCheckView>) {
      return (data as List)
              .map((e) => deserialize<_imjs2tlg.PlanCheckView>(e))
              .toList()
          as T;
    }
    if (t == List<_i979ko1h.GrowthCaseView>) {
      return (data as List)
              .map((e) => deserialize<_i979ko1h.GrowthCaseView>(e))
              .toList()
          as T;
    }
    if (t == List<_iejetk6y.RentBuyPointView>) {
      return (data as List)
              .map((e) => deserialize<_iejetk6y.RentBuyPointView>(e))
              .toList()
          as T;
    }
    if (t == List<_i5ormlco.PlanMonthView>) {
      return (data as List)
              .map((e) => deserialize<_i5ormlco.PlanMonthView>(e))
              .toList()
          as T;
    }
    if (t == List<_icofyg6a.PlanCutView>) {
      return (data as List)
              .map((e) => deserialize<_icofyg6a.PlanCutView>(e))
              .toList()
          as T;
    }
    if (t == List<_inylos9v.DocumentSuggestion>) {
      return (data as List)
              .map((e) => deserialize<_inylos9v.DocumentSuggestion>(e))
              .toList()
          as T;
    }
    if (t == List<_ifz8weqz.WalletNetwork>) {
      return (data as List)
              .map((e) => deserialize<_ifz8weqz.WalletNetwork>(e))
              .toList()
          as T;
    }
    if (t == List<_id3mj5jh.CryptoBreakdownRow>) {
      return (data as List)
              .map((e) => deserialize<_id3mj5jh.CryptoBreakdownRow>(e))
              .toList()
          as T;
    }
    if (t == List<_ihwosu5p.NetWorthPoint>) {
      return (data as List)
              .map((e) => deserialize<_ihwosu5p.NetWorthPoint>(e))
              .toList()
          as T;
    }
    if (t == List<_if6ke1e2.NetWorthCurrencyRow>) {
      return (data as List)
              .map((e) => deserialize<_if6ke1e2.NetWorthCurrencyRow>(e))
              .toList()
          as T;
    }
    if (t == List<_i2p47r1m.NetWorthEntityRow>) {
      return (data as List)
              .map((e) => deserialize<_i2p47r1m.NetWorthEntityRow>(e))
              .toList()
          as T;
    }
    if (t == List<_ieg4kkwo.NetWorthAccountRow>) {
      return (data as List)
              .map((e) => deserialize<_ieg4kkwo.NetWorthAccountRow>(e))
              .toList()
          as T;
    }
    if (t == List<_ic4zfx3b.TaxBandSliceView>) {
      return (data as List)
              .map((e) => deserialize<_ic4zfx3b.TaxBandSliceView>(e))
              .toList()
          as T;
    }
    if (t == List<_i6llsezf.TaxReportLineView>) {
      return (data as List)
              .map((e) => deserialize<_i6llsezf.TaxReportLineView>(e))
              .toList()
          as T;
    }
    if (t == List<_ivss6b81.TaxLiabilityView>) {
      return (data as List)
              .map((e) => deserialize<_ivss6b81.TaxLiabilityView>(e))
              .toList()
          as T;
    }
    if (t == List<_i97pej5a.TaxRuleCaveatView>) {
      return (data as List)
              .map((e) => deserialize<_i97pej5a.TaxRuleCaveatView>(e))
              .toList()
          as T;
    }
    if (t == List<_ixm9q9lk.TaxFigureView>) {
      return (data as List)
              .map((e) => deserialize<_ixm9q9lk.TaxFigureView>(e))
              .toList()
          as T;
    }
    if (t == Map<String, String>) {
      return (data as Map).map(
        (k, v) => MapEntry(deserialize<String>(k), deserialize<String>(v)),
      ) as T;
    }
    if (t == List<_iuft4v7q.TaxOpportunityView>) {
      return (data as List)
              .map((e) => deserialize<_iuft4v7q.TaxOpportunityView>(e))
              .toList()
          as T;
    }
    if (t == List<_ilbx4erh.TaxSummaryCategoryTotalView>) {
      return (data as List)
              .map((e) => deserialize<_ilbx4erh.TaxSummaryCategoryTotalView>(e))
              .toList()
          as T;
    }
    if (t == List<_iabhnw50.TaxSummarySalesTaxRateView>) {
      return (data as List)
              .map((e) => deserialize<_iabhnw50.TaxSummarySalesTaxRateView>(e))
              .toList()
          as T;
    }
    if (t == List<_it9yyajv.TaxSummarySalesTaxQuarterView>) {
      return (data as List)
              .map(
                (e) => deserialize<_it9yyajv.TaxSummarySalesTaxQuarterView>(e),
              )
              .toList()
          as T;
    }
    if (t == List<_ij9k0z9z.TaxSummaryWalletView>) {
      return (data as List)
              .map((e) => deserialize<_ij9k0z9z.TaxSummaryWalletView>(e))
              .toList()
          as T;
    }
    if (t == List<_iok5qj2e.TaxSummaryFxNoteView>) {
      return (data as List)
              .map((e) => deserialize<_iok5qj2e.TaxSummaryFxNoteView>(e))
              .toList()
          as T;
    }
    if (t == List<_imsv7m6w.TransactionLineInput>) {
      return (data as List)
              .map((e) => deserialize<_imsv7m6w.TransactionLineInput>(e))
              .toList()
          as T;
    }
    if (t == List<_ilixdhed.TransactionView>) {
      return (data as List)
              .map((e) => deserialize<_ilixdhed.TransactionView>(e))
              .toList()
          as T;
    }
    if (t == List<_ipio7ws3.TransactionLine>) {
      return (data as List)
              .map((e) => deserialize<_ipio7ws3.TransactionLine>(e))
              .toList()
          as T;
    }
    if (t == _is.getType<List<_ifz8weqz.WalletNetwork>?>()) {
      return (data != null
              ? (data as List)
                    .map((e) => deserialize<_ifz8weqz.WalletNetwork>(e))
                    .toList()
              : null)
          as T;
    }
    if (t == List<_icbqx9y3.WalletPreviewNetwork>) {
      return (data as List)
              .map((e) => deserialize<_icbqx9y3.WalletPreviewNetwork>(e))
              .toList()
          as T;
    }
    if (t == List<_i3fh9aci.Account>) {
      return (data as List)
              .map((e) => deserialize<_i3fh9aci.Account>(e))
              .toList()
          as T;
    }
    if (t == List<_is.UuidValue>) {
      return (data as List).map((e) => deserialize<_is.UuidValue>(e)).toList()
          as T;
    }
    if (t == List<_itqzh2rv.AccountValuation>) {
      return (data as List)
              .map((e) => deserialize<_itqzh2rv.AccountValuation>(e))
              .toList()
          as T;
    }
    if (t == List<_ihq3j0fx.AgentConversation>) {
      return (data as List)
              .map((e) => deserialize<_ihq3j0fx.AgentConversation>(e))
              .toList()
          as T;
    }
    if (t == List<_ixbh63dx.AgentMessage>) {
      return (data as List)
              .map((e) => deserialize<_ixbh63dx.AgentMessage>(e))
              .toList()
          as T;
    }
    if (t == List<_iqa5uoc4.AgentProposal>) {
      return (data as List)
              .map((e) => deserialize<_iqa5uoc4.AgentProposal>(e))
              .toList()
          as T;
    }
    if (t == List<_i8fy0qox.AgentAccessTokenView>) {
      return (data as List)
              .map((e) => deserialize<_i8fy0qox.AgentAccessTokenView>(e))
              .toList()
          as T;
    }
    if (t == List<_i4bsd5ox.AgentConnectionView>) {
      return (data as List)
              .map((e) => deserialize<_i4bsd5ox.AgentConnectionView>(e))
              .toList()
          as T;
    }
    if (t == List<_inwbkajl.AllocationInput>) {
      return (data as List)
              .map((e) => deserialize<_inwbkajl.AllocationInput>(e))
              .toList()
          as T;
    }
    if (t == List<_ihbdj8p6.BudgetTemplate>) {
      return (data as List)
              .map((e) => deserialize<_ihbdj8p6.BudgetTemplate>(e))
              .toList()
          as T;
    }
    if (t == List<_iz4ekkcc.BudgetTemplateLine>) {
      return (data as List)
              .map((e) => deserialize<_iz4ekkcc.BudgetTemplateLine>(e))
              .toList()
          as T;
    }
    if (t == List<_iwlneq7u.Category>) {
      return (data as List)
              .map((e) => deserialize<_iwlneq7u.Category>(e))
              .toList()
          as T;
    }
    if (t == List<_ijr5552g.DataImport>) {
      return (data as List)
              .map((e) => deserialize<_ijr5552g.DataImport>(e))
              .toList()
          as T;
    }
    if (t == List<_if2ry2np.Entity>) {
      return (data as List)
              .map((e) => deserialize<_if2ry2np.Entity>(e))
              .toList()
          as T;
    }
    if (t == List<_im3neacv.EntitySummaryView>) {
      return (data as List)
              .map((e) => deserialize<_im3neacv.EntitySummaryView>(e))
              .toList()
          as T;
    }
    if (t == List<_iuyjld9f.EnvelopeGoal>) {
      return (data as List)
              .map((e) => deserialize<_iuyjld9f.EnvelopeGoal>(e))
              .toList()
          as T;
    }
    if (t == List<_igwnqatb.Envelope>) {
      return (data as List)
              .map((e) => deserialize<_igwnqatb.Envelope>(e))
              .toList()
          as T;
    }
    if (t == List<_il4qra11.LifeGoalView>) {
      return (data as List)
              .map((e) => deserialize<_il4qra11.LifeGoalView>(e))
              .toList()
          as T;
    }
    if (t == List<_id1312js.ImaginedScenario>) {
      return (data as List)
              .map((e) => deserialize<_id1312js.ImaginedScenario>(e))
              .toList()
          as T;
    }
    if (t == List<_izagyfe8.Institution>) {
      return (data as List)
              .map((e) => deserialize<_izagyfe8.Institution>(e))
              .toList()
          as T;
    }
    if (t == List<_ikhzwrbf.Contact>) {
      return (data as List)
              .map((e) => deserialize<_ikhzwrbf.Contact>(e))
              .toList()
          as T;
    }
    if (t == List<_ifao5zfc.ExpectedInvoiceIncomeView>) {
      return (data as List)
              .map((e) => deserialize<_ifao5zfc.ExpectedInvoiceIncomeView>(e))
              .toList()
          as T;
    }
    if (t == List<_iab1c098.LedgerAccount>) {
      return (data as List)
              .map((e) => deserialize<_iab1c098.LedgerAccount>(e))
              .toList()
          as T;
    }
    if (t == List<_in0sxdux.JournalLineInput>) {
      return (data as List)
              .map((e) => deserialize<_in0sxdux.JournalLineInput>(e))
              .toList()
          as T;
    }
    if (t == List<_ixvlhhyv.Journal>) {
      return (data as List)
              .map((e) => deserialize<_ixvlhhyv.Journal>(e))
              .toList()
          as T;
    }
    if (t == List<_icjh3b69.JournalLine>) {
      return (data as List)
              .map((e) => deserialize<_icjh3b69.JournalLine>(e))
              .toList()
          as T;
    }
    if (t == List<_ictk02ka.AuditEvent>) {
      return (data as List)
              .map((e) => deserialize<_ictk02ka.AuditEvent>(e))
              .toList()
          as T;
    }
    if (t == List<_imay763y.EntityMemberView>) {
      return (data as List)
              .map((e) => deserialize<_imay763y.EntityMemberView>(e))
              .toList()
          as T;
    }
    if (t == List<_iaw2v62h.EntityInviteView>) {
      return (data as List)
              .map((e) => deserialize<_iaw2v62h.EntityInviteView>(e))
              .toList()
          as T;
    }
    if (t == List<_ild31pb0.Notice>) {
      return (data as List)
              .map((e) => deserialize<_ild31pb0.Notice>(e))
              .toList()
          as T;
    }
    if (t == List<_i2xhh3nq.Payee>) {
      return (data as List).map((e) => deserialize<_i2xhh3nq.Payee>(e)).toList()
          as T;
    }
    if (t == List<_iyqk0wcc.PlaidConnection>) {
      return (data as List)
              .map((e) => deserialize<_iyqk0wcc.PlaidConnection>(e))
              .toList()
          as T;
    }
    if (t == List<_iuwummlr.LifePreference>) {
      return (data as List)
              .map((e) => deserialize<_iuwummlr.LifePreference>(e))
              .toList()
          as T;
    }
    if (t == List<_i3sluuic.DocumentLinkView>) {
      return (data as List)
              .map((e) => deserialize<_i3sluuic.DocumentLinkView>(e))
              .toList()
          as T;
    }
    if (t == List<_ipwwe7l2.InboxReceipt>) {
      return (data as List)
              .map((e) => deserialize<_ipwwe7l2.InboxReceipt>(e))
              .toList()
          as T;
    }
    if (t == List<_izp0nooj.ReceiptSummary>) {
      return (data as List)
              .map((e) => deserialize<_izp0nooj.ReceiptSummary>(e))
              .toList()
          as T;
    }
    if (t == List<_i6lbncsb.RecurringTransaction>) {
      return (data as List)
              .map((e) => deserialize<_i6lbncsb.RecurringTransaction>(e))
              .toList()
          as T;
    }
    if (t == _is.getType<List<_is.UuidValue>?>()) {
      return (data != null
              ? (data as List)
                    .map((e) => deserialize<_is.UuidValue>(e))
                    .toList()
              : null)
          as T;
    }
    if (t == List<_ijvd4zl8.SpendingRow>) {
      return (data as List)
              .map((e) => deserialize<_ijvd4zl8.SpendingRow>(e))
              .toList()
          as T;
    }
    if (t == List<_ipz3w5am.BudgetMonthSummary>) {
      return (data as List)
              .map((e) => deserialize<_ipz3w5am.BudgetMonthSummary>(e))
              .toList()
          as T;
    }
    if (t == List<_i687t6y5.TaxCategoryView>) {
      return (data as List)
              .map((e) => deserialize<_i687t6y5.TaxCategoryView>(e))
              .toList()
          as T;
    }
    if (t == List<_i5r4fio6.TaxDeadlineView>) {
      return (data as List)
              .map((e) => deserialize<_i5r4fio6.TaxDeadlineView>(e))
              .toList()
          as T;
    }
    if (t == List<_i4wqhpw2.TransactionRule>) {
      return (data as List)
              .map((e) => deserialize<_i4wqhpw2.TransactionRule>(e))
              .toList()
          as T;
    }
    if (t == List<_iw07wj0h.TransactionView>) {
      return (data as List)
              .map((e) => deserialize<_iw07wj0h.TransactionView>(e))
              .toList()
          as T;
    }
    if (t == List<_iyod81ld.ImportRow>) {
      return (data as List)
              .map((e) => deserialize<_iyod81ld.ImportRow>(e))
              .toList()
          as T;
    }
    if (t == List<_ifz8weqz.WalletNetwork>) {
      return (data as List)
              .map((e) => deserialize<_ifz8weqz.WalletNetwork>(e))
              .toList()
          as T;
    }
    if (t == _is.getType<List<_ifz8weqz.WalletNetwork>?>()) {
      return (data != null
              ? (data as List)
                    .map((e) => deserialize<_ifz8weqz.WalletNetwork>(e))
                    .toList()
              : null)
          as T;
    }
    if (t == List<_inqpauom.WalletNetworkState>) {
      return (data as List)
              .map((e) => deserialize<_inqpauom.WalletNetworkState>(e))
              .toList()
          as T;
    }
    if (t == List<_igcr1vxe.Wallet>) {
      return (data as List)
              .map((e) => deserialize<_igcr1vxe.Wallet>(e))
              .toList()
          as T;
    }
    if (t == List<_icu5m6lt.WalletHolding>) {
      return (data as List)
              .map((e) => deserialize<_icu5m6lt.WalletHolding>(e))
              .toList()
          as T;
    }
    if (t == List<_imzwq91q.WalletTransaction>) {
      return (data as List)
              .map((e) => deserialize<_imzwq91q.WalletTransaction>(e))
              .toList()
          as T;
    }
    if (t == List<_ilgsya0a.WalletTaxYearSummary>) {
      return (data as List)
              .map((e) => deserialize<_ilgsya0a.WalletTaxYearSummary>(e))
              .toList()
          as T;
    }
    if (t == List<String>) {
      return (data as List).map((e) => deserialize<String>(e)).toList() as T;
    }
    if (t == _is.getType<List<String>?>()) {
      return (data != null
              ? (data as List).map((e) => deserialize<String>(e)).toList()
              : null)
          as T;
    }
    final modules = deserializationMetadata.modulesForDeserialization(
      t,
      className: rawDataClassName,
    );
    for (final module in modules) {
      try {
        return module.deserialize<T>(data, t);
      } on _is.DeserializationTypeNotFoundException catch (_) {}
    }

    return super.deserialize<T>(data, t);
  }

  static String? getClassNameForType(Type type) {
    return switch (type) {
      _iz2jf14v.Account => 'Account',
      _i53yl4yp.AccountBalancesView => 'AccountBalancesView',
      _i87oqvv1.AccountValuation => 'AccountValuation',
      _ig9cy6ku.ValuationSource => 'ValuationSource',
      _i8g2gx4m.AgentCitation => 'AgentCitation',
      _isfmgqgu.AgentConversation => 'AgentConversation',
      _i769eo9u.AgentEvent => 'AgentEvent',
      _iyhb15ax.AgentEventKind => 'AgentEventKind',
      _inwxyid7.AgentMessage => 'AgentMessage',
      _iy2njbiw.AgentMessageRole => 'AgentMessageRole',
      _iqh65hzq.AgentProposal => 'AgentProposal',
      _idxyy01n.AgentProposalKind => 'AgentProposalKind',
      _iksk16ej.AgentProposalStatus => 'AgentProposalStatus',
      _ic667156.AgentProvider => 'AgentProvider',
      _ipqgbdtd.AgentProviderSettings => 'AgentProviderSettings',
      _i0760q1h.AgentProviderSettingsView => 'AgentProviderSettingsView',
      _i4sa9v23.AgentUsagePurpose => 'AgentUsagePurpose',
      _igo4k2bu.AgentUsageRecord => 'AgentUsageRecord',
      _ivok33cy.AgentUsageReservation => 'AgentUsageReservation',
      _iw3znqik.AgentUsageReservationState => 'AgentUsageReservationState',
      _ipqjijih.AgentUsageView => 'AgentUsageView',
      _i8betnj7.AgentAccessToken => 'AgentAccessToken',
      _iis6jewo.AgentAccessTokenCreated => 'AgentAccessTokenCreated',
      _i4mcrc97.AgentAccessTokenView => 'AgentAccessTokenView',
      _ijwp5oh1.AgentAccessLevel => 'AgentAccessLevel',
      _iv8rgh56.AgentConnectionView => 'AgentConnectionView',
      _iqz7b7iz.AgentOAuthClient => 'AgentOAuthClient',
      _iuu4nkml.AgentOAuthConsentView => 'AgentOAuthConsentView',
      _ij3qsi27.AgentOAuthDecision => 'AgentOAuthDecision',
      _ics6i9qq.AgentOAuthGrant => 'AgentOAuthGrant',
      _i0r4x05k.AgentOAuthRegistration => 'AgentOAuthRegistration',
      _ijin0210.AgentOAuthRequest => 'AgentOAuthRequest',
      _iufeehk4.AgentView => 'AgentView',
      _i09068cv.AgentViewDocument => 'AgentViewDocument',
      _iqje9mi5.AuditAction => 'AuditAction',
      _ijhj7cd7.AuditEvent => 'AuditEvent',
      _i2sn5a56.AuditSubject => 'AuditSubject',
      _iq2w1sa5.Entitlement => 'Entitlement',
      _ipnf4x0i.EntitlementSource => 'EntitlementSource',
      _imqwzx9j.EntitlementStatus => 'EntitlementStatus',
      _iw7l0hzr.SolanaBillingChallenge => 'SolanaBillingChallenge',
      _iwxkomal.SolanaPlanView => 'SolanaPlanView',
      _in1nt6tx.StripeCustomer => 'StripeCustomer',
      _iouaddet.AllocationInput => 'AllocationInput',
      _ixyov90t.BudgetMonthSummary => 'BudgetMonthSummary',
      _ihanl5km.BudgetMonthView => 'BudgetMonthView',
      _ii8h2sft.EnvelopeMonthView => 'EnvelopeMonthView',
      _i01fne9j.BudgetTemplate => 'BudgetTemplate',
      _iagnrffn.BudgetTemplateLine => 'BudgetTemplateLine',
      _iwxpkdmg.Category => 'Category',
      _i4zfq652.Confidence => 'Confidence',
      _iynfhhr3.SyncStatus => 'SyncStatus',
      _ifkkj8i4.DataImport => 'DataImport',
      _ioc0mxum.DataImportAccountView => 'DataImportAccountView',
      _ilr4dxr8.DataImportBlob => 'DataImportBlob',
      _ivweouxc.DataImportLink => 'DataImportLink',
      _iwmwzzqo.DataImportNote => 'DataImportNote',
      _iyla2pog.DataImportProgress => 'DataImportProgress',
      _in514vlh.DataImportSource => 'DataImportSource',
      _i7poheen.DataImportStatus => 'DataImportStatus',
      _iilszce7.DataImportSummary => 'DataImportSummary',
      _i0pgdgto.YnabPlanChoice => 'YnabPlanChoice',
      _i8zowsb0.YnabPlanList => 'YnabPlanList',
      _i03vgs6n.ChangeScope => 'ChangeScope',
      _iamyw1yn.Entity => 'Entity',
      _is12mxpv.EntityChangedEvent => 'EntityChangedEvent',
      _ihqn2h4c.EntitySummaryView => 'EntitySummaryView',
      _ifl4yivq.EnvelopeGoal => 'EnvelopeGoal',
      _i61aeoqs.EnvelopeGoalKind => 'EnvelopeGoalKind',
      _ikt21dfw.Envelope => 'Envelope',
      _iozei2bz.AgentAllowanceExhaustedException =>
        'AgentAllowanceExhaustedException',
      _iurccglg.AgentProviderException => 'AgentProviderException',
      _i6p28blo.AgentProviderUnavailableException =>
        'AgentProviderUnavailableException',
      _io2kod1y.AuthenticationRequiredException =>
        'AuthenticationRequiredException',
      _i9zkhl6f.BillingProviderException => 'BillingProviderException',
      _i5kq7itn.BillingRailUnavailableException =>
        'BillingRailUnavailableException',
      _ik3lny6q.EntitlementRequiredException => 'EntitlementRequiredException',
      _iha6yc5u.ForbiddenException => 'ForbiddenException',
      _if5umnl3.FxRateUnavailableException => 'FxRateUnavailableException',
      _i2i3p91c.JournalDraftChangedException => 'JournalDraftChangedException',
      _izob2ctl.NotFoundException => 'NotFoundException',
      _i4yu9vcq.TaxRulesUnavailableException => 'TaxRulesUnavailableException',
      _igpdbyom.ValidationException => 'ValidationException',
      _i4nmh6wd.WalletPreviewRateLimitedException =>
        'WalletPreviewRateLimitedException',
      _iuflqeka.FxBackfillFutureCallFetchModel =>
        'FxBackfillFutureCallFetchModel',
      _i8cxakqz.FxLatestSnapshot => 'FxLatestSnapshot',
      _ifsg8hc8.FxProvider => 'FxProvider',
      _i8bj7347.FxQuoteView => 'FxQuoteView',
      _i46rvf1t.FxRate => 'FxRate',
      _i15udi7x.FxRateQuote => 'FxRateQuote',
      _idawswl5.GoalAdjustmentView => 'GoalAdjustmentView',
      _ilbew294.GoalIllustrationView => 'GoalIllustrationView',
      _iyudl84j.GoalInputView => 'GoalInputView',
      _iwzo9jpi.GoalPlanRequest => 'GoalPlanRequest',
      _ijwnnn4s.GoalPlanView => 'GoalPlanView',
      _iekkgp9q.GoalSourceView => 'GoalSourceView',
      _ikln8egz.GoalStartView => 'GoalStartView',
      _ifxkkcvq.GoalSuggestionView => 'GoalSuggestionView',
      _in12f4ex.GoalTemplateView => 'GoalTemplateView',
      _ii4xxxef.IncomeIdeaView => 'IncomeIdeaView',
      _iinxg4w7.IncomeIdeasView => 'IncomeIdeasView',
      _i629rbc4.LifeGoal => 'LifeGoal',
      _igjfd3zu.LifeGoalKind => 'LifeGoalKind',
      _i2pfdkbh.LifeGoalView => 'LifeGoalView',
      _i2mb1wlt.PayBenchmarkView => 'PayBenchmarkView',
      _i1zxd9tk.SpendingQuestionView => 'SpendingQuestionView',
      _ij92xyhg.BigCostOutcomeView => 'BigCostOutcomeView',
      _idiirwo5.ImagineChangeKind => 'ImagineChangeKind',
      _ib3d4r3h.ImagineChoiceView => 'ImagineChoiceView',
      _iuz810ds.ImagineIdeaView => 'ImagineIdeaView',
      _ihuj3vhi.ImagineInputView => 'ImagineInputView',
      _i09en1d1.ImagineRequest => 'ImagineRequest',
      _iyhanjym.ImagineSourceView => 'ImagineSourceView',
      _i4xkrujn.ImagineStartView => 'ImagineStartView',
      _i8mm9rke.ImagineWorkKind => 'ImagineWorkKind',
      _il7d0tzo.ImaginedBudgetLineView => 'ImaginedBudgetLineView',
      _izov5ds2.ImaginedChangeInput => 'ImaginedChangeInput',
      _i4nrenbm.ImaginedFutureView => 'ImaginedFutureView',
      _iq8v6nbp.ImaginedScenario => 'ImaginedScenario',
      _ieh0yveh.ImaginedYearView => 'ImaginedYearView',
      _ird5tc3p.TakeHomeLineView => 'TakeHomeLineView',
      _ivnlubr4.TakeHomeView => 'TakeHomeView',
      _ikgmcjq7.Institution => 'Institution',
      _iclizrec.InstitutionLocation => 'InstitutionLocation',
      _irktx9wy.Contact => 'Contact',
      _ieo52hxk.ContactInput => 'ContactInput',
      _i90qtcko.ExpectedInvoiceIncomeView => 'ExpectedInvoiceIncomeView',
      _ito1mt8v.Invoice => 'Invoice',
      _iboc36sz.InvoiceCurrencyTotalView => 'InvoiceCurrencyTotalView',
      _icczakah.InvoiceDelivery => 'InvoiceDelivery',
      _iuovx7io.InvoiceDeliveryKind => 'InvoiceDeliveryKind',
      _ifje9e7g.InvoiceDisplayState => 'InvoiceDisplayState',
      _ifpoms2i.InvoiceDraftInput => 'InvoiceDraftInput',
      _ip0bsqst.InvoiceLine => 'InvoiceLine',
      _i0iogayq.InvoiceLineInput => 'InvoiceLineInput',
      _iiutgdz3.InvoiceLineTaxKind => 'InvoiceLineTaxKind',
      _ihl8cxh6.InvoiceListItem => 'InvoiceListItem',
      _izc8j32w.InvoiceListView => 'InvoiceListView',
      _inch4yaj.InvoicePayment => 'InvoicePayment',
      _iuf7ady8.InvoiceProfile => 'InvoiceProfile',
      _i4ohtbm3.InvoiceProfileInput => 'InvoiceProfileInput',
      _ieagfwzz.InvoiceProfileView => 'InvoiceProfileView',
      _iis47blz.InvoiceSource => 'InvoiceSource',
      _it9d6hm1.InvoiceStatus => 'InvoiceStatus',
      _ixlwp6px.InvoiceTaxRoundingMethod => 'InvoiceTaxRoundingMethod',
      _isoresp1.InvoiceTaxSummaryView => 'InvoiceTaxSummaryView',
      _ijzylexe.InvoiceView => 'InvoiceView',
      _iqqjzj2w.Journal => 'Journal',
      _ir2x9nup.JournalDraftConfirmation => 'JournalDraftConfirmation',
      _i6l0fo54.JournalLine => 'JournalLine',
      _id7zp91q.JournalLineInput => 'JournalLineInput',
      _ivazbnnp.LedgerAccount => 'LedgerAccount',
      _i7t4btg4.LedgerPeriodLock => 'LedgerPeriodLock',
      _i5gsx3ds.TrialBalanceRowView => 'TrialBalanceRowView',
      _i7q128aw.TrialBalanceView => 'TrialBalanceView',
      _it063edt.EntityInvite => 'EntityInvite',
      _i8sv94iu.EntityInviteCreated => 'EntityInviteCreated',
      _irsb8bau.EntityInvitePreview => 'EntityInvitePreview',
      _i4ixpnmw.EntityInviteView => 'EntityInviteView',
      _i13bpocy.EntityMember => 'EntityMember',
      _iiz42416.EntityMemberView => 'EntityMemberView',
      _iu532oub.EntityRole => 'EntityRole',
      _igdgld5u.MonthlyAllocation => 'MonthlyAllocation',
      _itjvsy9x.FineReviewCurrencyView => 'FineReviewCurrencyView',
      _iyx840oh.FineReviewLineView => 'FineReviewLineView',
      _imxwk3jt.FineReviewView => 'FineReviewView',
      _is7ha23q.Notice => 'Notice',
      _i96lg6oj.NoticeDraft => 'NoticeDraft',
      _ignezpci.Payee => 'Payee',
      _i1vmvtrm.PlaidConnection => 'PlaidConnection',
      _ikix5u8n.PrivateAiStatus => 'PrivateAiStatus',
      _i1bis6rt.PrivateGuide => 'PrivateGuide',
      _izdveuq1.ProjectDraft => 'ProjectDraft',
      _iihbx3e0.PurchaseDecision => 'PurchaseDecision',
      _is2plg7u.PurchaseReference => 'PurchaseReference',
      _i4nn7aei.CarFinanceType => 'CarFinanceType',
      _izfz06qu.CarOptionInput => 'CarOptionInput',
      _icz5q7ga.CarOptionView => 'CarOptionView',
      _i5ydv691.CarPlanRequest => 'CarPlanRequest',
      _il3cvcn4.CarPlanView => 'CarPlanView',
      _ixabveh2.EquityPointView => 'EquityPointView',
      _i979ko1h.GrowthCaseView => 'GrowthCaseView',
      _ioqywhyt.HomeBuyerType => 'HomeBuyerType',
      _i78n6aiq.HomePlanRequest => 'HomePlanRequest',
      _ij05ws5f.HomePlanView => 'HomePlanView',
      _i8gtg4qz.HousePriceTrendView => 'HousePriceTrendView',
      _iwqk2tdt.LifePreference => 'LifePreference',
      _i5peq1ex.LifePreferenceTopic => 'LifePreferenceTopic',
      _iz099vkq.MortgageRepayment => 'MortgageRepayment',
      _imjs2tlg.PlanCheckView => 'PlanCheckView',
      _icofyg6a.PlanCutView => 'PlanCutView',
      _i5ormlco.PlanMonthView => 'PlanMonthView',
      _iyfyb9wr.PlanSourceView => 'PlanSourceView',
      _i30oj5nz.PurchaseReasonInput => 'PurchaseReasonInput',
      _ii8b7mab.PurchaseWhatIfView => 'PurchaseWhatIfView',
      _iejetk6y.RentBuyPointView => 'RentBuyPointView',
      _itj5zk3r.WeighedReasonView => 'WeighedReasonView',
      _ip5o2cwz.DocumentLink => 'DocumentLink',
      _iuncjqc9.DocumentLinkView => 'DocumentLinkView',
      _ircl2kf6.DocumentReading => 'DocumentReading',
      _inylos9v.DocumentSuggestion => 'DocumentSuggestion',
      _i040jp58.InboxReceipt => 'InboxReceipt',
      _it5m4ofp.ReceiptAttachment => 'ReceiptAttachment',
      _iuhpjei8.ReceiptReview => 'ReceiptReview',
      _iumxv1y0.ReceiptSuggestions => 'ReceiptSuggestions',
      _ifyspefa.ReceiptSummary => 'ReceiptSummary',
      _ibo9yrww.ReceiptUpload => 'ReceiptUpload',
      _i9is7zb8.RecurringTransaction => 'RecurringTransaction',
      _i9t71w04.CryptoBreakdownGrouping => 'CryptoBreakdownGrouping',
      _id3mj5jh.CryptoBreakdownRow => 'CryptoBreakdownRow',
      _ivz6et46.CryptoBreakdownView => 'CryptoBreakdownView',
      _ieg4kkwo.NetWorthAccountRow => 'NetWorthAccountRow',
      _if6ke1e2.NetWorthCurrencyRow => 'NetWorthCurrencyRow',
      _i2p47r1m.NetWorthEntityRow => 'NetWorthEntityRow',
      _iiyi1fdi.NetWorthGranularity => 'NetWorthGranularity',
      _izpykydm.NetWorthHistoryView => 'NetWorthHistoryView',
      _ihwosu5p.NetWorthPoint => 'NetWorthPoint',
      _idk5va87.NetWorthView => 'NetWorthView',
      _ijpgwwdu.ReportGrouping => 'ReportGrouping',
      _ikppksh7.SpendingRow => 'SpendingRow',
      _i99f9doz.UserSettings => 'UserSettings',
      _ic4zfx3b.TaxBandSliceView => 'TaxBandSliceView',
      _iv5oayw3.TaxCategoryView => 'TaxCategoryView',
      _i63eatye.TaxDeadlineView => 'TaxDeadlineView',
      _ixm9q9lk.TaxFigureView => 'TaxFigureView',
      _ivss6b81.TaxLiabilityView => 'TaxLiabilityView',
      _iuft4v7q.TaxOpportunityView => 'TaxOpportunityView',
      _i20z9jax.TaxProfileRecord => 'TaxProfileRecord',
      _i6llsezf.TaxReportLineView => 'TaxReportLineView',
      _inb54q20.TaxReportView => 'TaxReportView',
      _i97pej5a.TaxRuleCaveatView => 'TaxRuleCaveatView',
      _ilbx4erh.TaxSummaryCategoryTotalView => 'TaxSummaryCategoryTotalView',
      _iok5qj2e.TaxSummaryFxNoteView => 'TaxSummaryFxNoteView',
      _it9yyajv.TaxSummarySalesTaxQuarterView =>
        'TaxSummarySalesTaxQuarterView',
      _iabhnw50.TaxSummarySalesTaxRateView => 'TaxSummarySalesTaxRateView',
      _i5jsilqj.TaxSummaryView => 'TaxSummaryView',
      _ij9k0z9z.TaxSummaryWalletView => 'TaxSummaryWalletView',
      _i6dj6ji0.TransactionRule => 'TransactionRule',
      _ibzcfs2k.ImportResult => 'ImportResult',
      _isp6bezg.ImportRow => 'ImportRow',
      _igokbqfh.ReconcileResult => 'ReconcileResult',
      _iqhl4hru.Transaction => 'Transaction',
      _i4fvctax.TransactionFlag => 'TransactionFlag',
      _ipd1rac6.TransactionInput => 'TransactionInput',
      _ioneruif.TransactionKind => 'TransactionKind',
      _ipio7ws3.TransactionLine => 'TransactionLine',
      _imsv7m6w.TransactionLineInput => 'TransactionLineInput',
      _i7f3q91r.TransactionPage => 'TransactionPage',
      _ioinkgwn.TransactionQuery => 'TransactionQuery',
      _i3rynkdl.TransactionStatus => 'TransactionStatus',
      _ilixdhed.TransactionView => 'TransactionView',
      _ign516jt.Transfer => 'Transfer',
      _iah0rmrk.TransferInput => 'TransferInput',
      _i3n9n3ej.TransferPeerView => 'TransferPeerView',
      _iw6q2afx.AssetPrice => 'AssetPrice',
      _iq0sbxsc.HoldingPosition => 'HoldingPosition',
      _i6j30n20.PriceQuality => 'PriceQuality',
      _iu1a5mev.PriceSource => 'PriceSource',
      _i4uehszw.SpamVerdict => 'SpamVerdict',
      _ilu5i0rn.Wallet => 'Wallet',
      _iqqppnaa.WalletHolding => 'WalletHolding',
      _i73xhbar.WalletNetworkState => 'WalletNetworkState',
      _iuw2colh.WalletPreview => 'WalletPreview',
      _icbqx9y3.WalletPreviewNetwork => 'WalletPreviewNetwork',
      _iq3dotek.WalletPreviewRateWindow => 'WalletPreviewRateWindow',
      _ipdq2p58.WalletSyncResult => 'WalletSyncResult',
      _ivsmsmw6.WalletTaxYearSummary => 'WalletTaxYearSummary',
      _i6m1jx15.WalletTransaction => 'WalletTransaction',
      _ => null,
    };
  }

  @override
  String? getClassNameForObject(Object? data) {
    String? className = super.getClassNameForObject(data);
    if (className != null) return className;

    if (data is Map<String, dynamic> && data['__className__'] is String) {
      return (data['__className__'] as String).replaceFirst('openbudget.', '');
    }

    switch (data) {
      case _iz2jf14v.Account():
        return 'Account';
      case _i53yl4yp.AccountBalancesView():
        return 'AccountBalancesView';
      case _i87oqvv1.AccountValuation():
        return 'AccountValuation';
      case _ig9cy6ku.ValuationSource():
        return 'ValuationSource';
      case _i8g2gx4m.AgentCitation():
        return 'AgentCitation';
      case _isfmgqgu.AgentConversation():
        return 'AgentConversation';
      case _i769eo9u.AgentEvent():
        return 'AgentEvent';
      case _iyhb15ax.AgentEventKind():
        return 'AgentEventKind';
      case _inwxyid7.AgentMessage():
        return 'AgentMessage';
      case _iy2njbiw.AgentMessageRole():
        return 'AgentMessageRole';
      case _iqh65hzq.AgentProposal():
        return 'AgentProposal';
      case _idxyy01n.AgentProposalKind():
        return 'AgentProposalKind';
      case _iksk16ej.AgentProposalStatus():
        return 'AgentProposalStatus';
      case _ic667156.AgentProvider():
        return 'AgentProvider';
      case _ipqgbdtd.AgentProviderSettings():
        return 'AgentProviderSettings';
      case _i0760q1h.AgentProviderSettingsView():
        return 'AgentProviderSettingsView';
      case _i4sa9v23.AgentUsagePurpose():
        return 'AgentUsagePurpose';
      case _igo4k2bu.AgentUsageRecord():
        return 'AgentUsageRecord';
      case _ivok33cy.AgentUsageReservation():
        return 'AgentUsageReservation';
      case _iw3znqik.AgentUsageReservationState():
        return 'AgentUsageReservationState';
      case _ipqjijih.AgentUsageView():
        return 'AgentUsageView';
      case _i8betnj7.AgentAccessToken():
        return 'AgentAccessToken';
      case _iis6jewo.AgentAccessTokenCreated():
        return 'AgentAccessTokenCreated';
      case _i4mcrc97.AgentAccessTokenView():
        return 'AgentAccessTokenView';
      case _ijwp5oh1.AgentAccessLevel():
        return 'AgentAccessLevel';
      case _iv8rgh56.AgentConnectionView():
        return 'AgentConnectionView';
      case _iqz7b7iz.AgentOAuthClient():
        return 'AgentOAuthClient';
      case _iuu4nkml.AgentOAuthConsentView():
        return 'AgentOAuthConsentView';
      case _ij3qsi27.AgentOAuthDecision():
        return 'AgentOAuthDecision';
      case _ics6i9qq.AgentOAuthGrant():
        return 'AgentOAuthGrant';
      case _i0r4x05k.AgentOAuthRegistration():
        return 'AgentOAuthRegistration';
      case _ijin0210.AgentOAuthRequest():
        return 'AgentOAuthRequest';
      case _iufeehk4.AgentView():
        return 'AgentView';
      case _i09068cv.AgentViewDocument():
        return 'AgentViewDocument';
      case _iqje9mi5.AuditAction():
        return 'AuditAction';
      case _ijhj7cd7.AuditEvent():
        return 'AuditEvent';
      case _i2sn5a56.AuditSubject():
        return 'AuditSubject';
      case _iq2w1sa5.Entitlement():
        return 'Entitlement';
      case _ipnf4x0i.EntitlementSource():
        return 'EntitlementSource';
      case _imqwzx9j.EntitlementStatus():
        return 'EntitlementStatus';
      case _iw7l0hzr.SolanaBillingChallenge():
        return 'SolanaBillingChallenge';
      case _iwxkomal.SolanaPlanView():
        return 'SolanaPlanView';
      case _in1nt6tx.StripeCustomer():
        return 'StripeCustomer';
      case _iouaddet.AllocationInput():
        return 'AllocationInput';
      case _ixyov90t.BudgetMonthSummary():
        return 'BudgetMonthSummary';
      case _ihanl5km.BudgetMonthView():
        return 'BudgetMonthView';
      case _ii8h2sft.EnvelopeMonthView():
        return 'EnvelopeMonthView';
      case _i01fne9j.BudgetTemplate():
        return 'BudgetTemplate';
      case _iagnrffn.BudgetTemplateLine():
        return 'BudgetTemplateLine';
      case _iwxpkdmg.Category():
        return 'Category';
      case _i4zfq652.Confidence():
        return 'Confidence';
      case _iynfhhr3.SyncStatus():
        return 'SyncStatus';
      case _ifkkj8i4.DataImport():
        return 'DataImport';
      case _ioc0mxum.DataImportAccountView():
        return 'DataImportAccountView';
      case _ilr4dxr8.DataImportBlob():
        return 'DataImportBlob';
      case _ivweouxc.DataImportLink():
        return 'DataImportLink';
      case _iwmwzzqo.DataImportNote():
        return 'DataImportNote';
      case _iyla2pog.DataImportProgress():
        return 'DataImportProgress';
      case _in514vlh.DataImportSource():
        return 'DataImportSource';
      case _i7poheen.DataImportStatus():
        return 'DataImportStatus';
      case _iilszce7.DataImportSummary():
        return 'DataImportSummary';
      case _i0pgdgto.YnabPlanChoice():
        return 'YnabPlanChoice';
      case _i8zowsb0.YnabPlanList():
        return 'YnabPlanList';
      case _i03vgs6n.ChangeScope():
        return 'ChangeScope';
      case _iamyw1yn.Entity():
        return 'Entity';
      case _is12mxpv.EntityChangedEvent():
        return 'EntityChangedEvent';
      case _ihqn2h4c.EntitySummaryView():
        return 'EntitySummaryView';
      case _ifl4yivq.EnvelopeGoal():
        return 'EnvelopeGoal';
      case _i61aeoqs.EnvelopeGoalKind():
        return 'EnvelopeGoalKind';
      case _ikt21dfw.Envelope():
        return 'Envelope';
      case _iozei2bz.AgentAllowanceExhaustedException():
        return 'AgentAllowanceExhaustedException';
      case _iurccglg.AgentProviderException():
        return 'AgentProviderException';
      case _i6p28blo.AgentProviderUnavailableException():
        return 'AgentProviderUnavailableException';
      case _io2kod1y.AuthenticationRequiredException():
        return 'AuthenticationRequiredException';
      case _i9zkhl6f.BillingProviderException():
        return 'BillingProviderException';
      case _i5kq7itn.BillingRailUnavailableException():
        return 'BillingRailUnavailableException';
      case _ik3lny6q.EntitlementRequiredException():
        return 'EntitlementRequiredException';
      case _iha6yc5u.ForbiddenException():
        return 'ForbiddenException';
      case _if5umnl3.FxRateUnavailableException():
        return 'FxRateUnavailableException';
      case _i2i3p91c.JournalDraftChangedException():
        return 'JournalDraftChangedException';
      case _izob2ctl.NotFoundException():
        return 'NotFoundException';
      case _i4yu9vcq.TaxRulesUnavailableException():
        return 'TaxRulesUnavailableException';
      case _igpdbyom.ValidationException():
        return 'ValidationException';
      case _i4nmh6wd.WalletPreviewRateLimitedException():
        return 'WalletPreviewRateLimitedException';
      case _iuflqeka.FxBackfillFutureCallFetchModel():
        return 'FxBackfillFutureCallFetchModel';
      case _i8cxakqz.FxLatestSnapshot():
        return 'FxLatestSnapshot';
      case _ifsg8hc8.FxProvider():
        return 'FxProvider';
      case _i8bj7347.FxQuoteView():
        return 'FxQuoteView';
      case _i46rvf1t.FxRate():
        return 'FxRate';
      case _i15udi7x.FxRateQuote():
        return 'FxRateQuote';
      case _idawswl5.GoalAdjustmentView():
        return 'GoalAdjustmentView';
      case _ilbew294.GoalIllustrationView():
        return 'GoalIllustrationView';
      case _iyudl84j.GoalInputView():
        return 'GoalInputView';
      case _iwzo9jpi.GoalPlanRequest():
        return 'GoalPlanRequest';
      case _ijwnnn4s.GoalPlanView():
        return 'GoalPlanView';
      case _iekkgp9q.GoalSourceView():
        return 'GoalSourceView';
      case _ikln8egz.GoalStartView():
        return 'GoalStartView';
      case _ifxkkcvq.GoalSuggestionView():
        return 'GoalSuggestionView';
      case _in12f4ex.GoalTemplateView():
        return 'GoalTemplateView';
      case _ii4xxxef.IncomeIdeaView():
        return 'IncomeIdeaView';
      case _iinxg4w7.IncomeIdeasView():
        return 'IncomeIdeasView';
      case _i629rbc4.LifeGoal():
        return 'LifeGoal';
      case _igjfd3zu.LifeGoalKind():
        return 'LifeGoalKind';
      case _i2pfdkbh.LifeGoalView():
        return 'LifeGoalView';
      case _i2mb1wlt.PayBenchmarkView():
        return 'PayBenchmarkView';
      case _i1zxd9tk.SpendingQuestionView():
        return 'SpendingQuestionView';
      case _ij92xyhg.BigCostOutcomeView():
        return 'BigCostOutcomeView';
      case _idiirwo5.ImagineChangeKind():
        return 'ImagineChangeKind';
      case _ib3d4r3h.ImagineChoiceView():
        return 'ImagineChoiceView';
      case _iuz810ds.ImagineIdeaView():
        return 'ImagineIdeaView';
      case _ihuj3vhi.ImagineInputView():
        return 'ImagineInputView';
      case _i09en1d1.ImagineRequest():
        return 'ImagineRequest';
      case _iyhanjym.ImagineSourceView():
        return 'ImagineSourceView';
      case _i4xkrujn.ImagineStartView():
        return 'ImagineStartView';
      case _i8mm9rke.ImagineWorkKind():
        return 'ImagineWorkKind';
      case _il7d0tzo.ImaginedBudgetLineView():
        return 'ImaginedBudgetLineView';
      case _izov5ds2.ImaginedChangeInput():
        return 'ImaginedChangeInput';
      case _i4nrenbm.ImaginedFutureView():
        return 'ImaginedFutureView';
      case _iq8v6nbp.ImaginedScenario():
        return 'ImaginedScenario';
      case _ieh0yveh.ImaginedYearView():
        return 'ImaginedYearView';
      case _ird5tc3p.TakeHomeLineView():
        return 'TakeHomeLineView';
      case _ivnlubr4.TakeHomeView():
        return 'TakeHomeView';
      case _ikgmcjq7.Institution():
        return 'Institution';
      case _iclizrec.InstitutionLocation():
        return 'InstitutionLocation';
      case _irktx9wy.Contact():
        return 'Contact';
      case _ieo52hxk.ContactInput():
        return 'ContactInput';
      case _i90qtcko.ExpectedInvoiceIncomeView():
        return 'ExpectedInvoiceIncomeView';
      case _ito1mt8v.Invoice():
        return 'Invoice';
      case _iboc36sz.InvoiceCurrencyTotalView():
        return 'InvoiceCurrencyTotalView';
      case _icczakah.InvoiceDelivery():
        return 'InvoiceDelivery';
      case _iuovx7io.InvoiceDeliveryKind():
        return 'InvoiceDeliveryKind';
      case _ifje9e7g.InvoiceDisplayState():
        return 'InvoiceDisplayState';
      case _ifpoms2i.InvoiceDraftInput():
        return 'InvoiceDraftInput';
      case _ip0bsqst.InvoiceLine():
        return 'InvoiceLine';
      case _i0iogayq.InvoiceLineInput():
        return 'InvoiceLineInput';
      case _iiutgdz3.InvoiceLineTaxKind():
        return 'InvoiceLineTaxKind';
      case _ihl8cxh6.InvoiceListItem():
        return 'InvoiceListItem';
      case _izc8j32w.InvoiceListView():
        return 'InvoiceListView';
      case _inch4yaj.InvoicePayment():
        return 'InvoicePayment';
      case _iuf7ady8.InvoiceProfile():
        return 'InvoiceProfile';
      case _i4ohtbm3.InvoiceProfileInput():
        return 'InvoiceProfileInput';
      case _ieagfwzz.InvoiceProfileView():
        return 'InvoiceProfileView';
      case _iis47blz.InvoiceSource():
        return 'InvoiceSource';
      case _it9d6hm1.InvoiceStatus():
        return 'InvoiceStatus';
      case _ixlwp6px.InvoiceTaxRoundingMethod():
        return 'InvoiceTaxRoundingMethod';
      case _isoresp1.InvoiceTaxSummaryView():
        return 'InvoiceTaxSummaryView';
      case _ijzylexe.InvoiceView():
        return 'InvoiceView';
      case _iqqjzj2w.Journal():
        return 'Journal';
      case _ir2x9nup.JournalDraftConfirmation():
        return 'JournalDraftConfirmation';
      case _i6l0fo54.JournalLine():
        return 'JournalLine';
      case _id7zp91q.JournalLineInput():
        return 'JournalLineInput';
      case _ivazbnnp.LedgerAccount():
        return 'LedgerAccount';
      case _i7t4btg4.LedgerPeriodLock():
        return 'LedgerPeriodLock';
      case _i5gsx3ds.TrialBalanceRowView():
        return 'TrialBalanceRowView';
      case _i7q128aw.TrialBalanceView():
        return 'TrialBalanceView';
      case _it063edt.EntityInvite():
        return 'EntityInvite';
      case _i8sv94iu.EntityInviteCreated():
        return 'EntityInviteCreated';
      case _irsb8bau.EntityInvitePreview():
        return 'EntityInvitePreview';
      case _i4ixpnmw.EntityInviteView():
        return 'EntityInviteView';
      case _i13bpocy.EntityMember():
        return 'EntityMember';
      case _iiz42416.EntityMemberView():
        return 'EntityMemberView';
      case _iu532oub.EntityRole():
        return 'EntityRole';
      case _igdgld5u.MonthlyAllocation():
        return 'MonthlyAllocation';
      case _itjvsy9x.FineReviewCurrencyView():
        return 'FineReviewCurrencyView';
      case _iyx840oh.FineReviewLineView():
        return 'FineReviewLineView';
      case _imxwk3jt.FineReviewView():
        return 'FineReviewView';
      case _is7ha23q.Notice():
        return 'Notice';
      case _i96lg6oj.NoticeDraft():
        return 'NoticeDraft';
      case _ignezpci.Payee():
        return 'Payee';
      case _i1vmvtrm.PlaidConnection():
        return 'PlaidConnection';
      case _ikix5u8n.PrivateAiStatus():
        return 'PrivateAiStatus';
      case _i1bis6rt.PrivateGuide():
        return 'PrivateGuide';
      case _izdveuq1.ProjectDraft():
        return 'ProjectDraft';
      case _iihbx3e0.PurchaseDecision():
        return 'PurchaseDecision';
      case _is2plg7u.PurchaseReference():
        return 'PurchaseReference';
      case _i4nn7aei.CarFinanceType():
        return 'CarFinanceType';
      case _izfz06qu.CarOptionInput():
        return 'CarOptionInput';
      case _icz5q7ga.CarOptionView():
        return 'CarOptionView';
      case _i5ydv691.CarPlanRequest():
        return 'CarPlanRequest';
      case _il3cvcn4.CarPlanView():
        return 'CarPlanView';
      case _ixabveh2.EquityPointView():
        return 'EquityPointView';
      case _i979ko1h.GrowthCaseView():
        return 'GrowthCaseView';
      case _ioqywhyt.HomeBuyerType():
        return 'HomeBuyerType';
      case _i78n6aiq.HomePlanRequest():
        return 'HomePlanRequest';
      case _ij05ws5f.HomePlanView():
        return 'HomePlanView';
      case _i8gtg4qz.HousePriceTrendView():
        return 'HousePriceTrendView';
      case _iwqk2tdt.LifePreference():
        return 'LifePreference';
      case _i5peq1ex.LifePreferenceTopic():
        return 'LifePreferenceTopic';
      case _iz099vkq.MortgageRepayment():
        return 'MortgageRepayment';
      case _imjs2tlg.PlanCheckView():
        return 'PlanCheckView';
      case _icofyg6a.PlanCutView():
        return 'PlanCutView';
      case _i5ormlco.PlanMonthView():
        return 'PlanMonthView';
      case _iyfyb9wr.PlanSourceView():
        return 'PlanSourceView';
      case _i30oj5nz.PurchaseReasonInput():
        return 'PurchaseReasonInput';
      case _ii8b7mab.PurchaseWhatIfView():
        return 'PurchaseWhatIfView';
      case _iejetk6y.RentBuyPointView():
        return 'RentBuyPointView';
      case _itj5zk3r.WeighedReasonView():
        return 'WeighedReasonView';
      case _ip5o2cwz.DocumentLink():
        return 'DocumentLink';
      case _iuncjqc9.DocumentLinkView():
        return 'DocumentLinkView';
      case _ircl2kf6.DocumentReading():
        return 'DocumentReading';
      case _inylos9v.DocumentSuggestion():
        return 'DocumentSuggestion';
      case _i040jp58.InboxReceipt():
        return 'InboxReceipt';
      case _it5m4ofp.ReceiptAttachment():
        return 'ReceiptAttachment';
      case _iuhpjei8.ReceiptReview():
        return 'ReceiptReview';
      case _iumxv1y0.ReceiptSuggestions():
        return 'ReceiptSuggestions';
      case _ifyspefa.ReceiptSummary():
        return 'ReceiptSummary';
      case _ibo9yrww.ReceiptUpload():
        return 'ReceiptUpload';
      case _i9is7zb8.RecurringTransaction():
        return 'RecurringTransaction';
      case _i9t71w04.CryptoBreakdownGrouping():
        return 'CryptoBreakdownGrouping';
      case _id3mj5jh.CryptoBreakdownRow():
        return 'CryptoBreakdownRow';
      case _ivz6et46.CryptoBreakdownView():
        return 'CryptoBreakdownView';
      case _ieg4kkwo.NetWorthAccountRow():
        return 'NetWorthAccountRow';
      case _if6ke1e2.NetWorthCurrencyRow():
        return 'NetWorthCurrencyRow';
      case _i2p47r1m.NetWorthEntityRow():
        return 'NetWorthEntityRow';
      case _iiyi1fdi.NetWorthGranularity():
        return 'NetWorthGranularity';
      case _izpykydm.NetWorthHistoryView():
        return 'NetWorthHistoryView';
      case _ihwosu5p.NetWorthPoint():
        return 'NetWorthPoint';
      case _idk5va87.NetWorthView():
        return 'NetWorthView';
      case _ijpgwwdu.ReportGrouping():
        return 'ReportGrouping';
      case _ikppksh7.SpendingRow():
        return 'SpendingRow';
      case _i99f9doz.UserSettings():
        return 'UserSettings';
      case _ic4zfx3b.TaxBandSliceView():
        return 'TaxBandSliceView';
      case _iv5oayw3.TaxCategoryView():
        return 'TaxCategoryView';
      case _i63eatye.TaxDeadlineView():
        return 'TaxDeadlineView';
      case _ixm9q9lk.TaxFigureView():
        return 'TaxFigureView';
      case _ivss6b81.TaxLiabilityView():
        return 'TaxLiabilityView';
      case _iuft4v7q.TaxOpportunityView():
        return 'TaxOpportunityView';
      case _i20z9jax.TaxProfileRecord():
        return 'TaxProfileRecord';
      case _i6llsezf.TaxReportLineView():
        return 'TaxReportLineView';
      case _inb54q20.TaxReportView():
        return 'TaxReportView';
      case _i97pej5a.TaxRuleCaveatView():
        return 'TaxRuleCaveatView';
      case _ilbx4erh.TaxSummaryCategoryTotalView():
        return 'TaxSummaryCategoryTotalView';
      case _iok5qj2e.TaxSummaryFxNoteView():
        return 'TaxSummaryFxNoteView';
      case _it9yyajv.TaxSummarySalesTaxQuarterView():
        return 'TaxSummarySalesTaxQuarterView';
      case _iabhnw50.TaxSummarySalesTaxRateView():
        return 'TaxSummarySalesTaxRateView';
      case _i5jsilqj.TaxSummaryView():
        return 'TaxSummaryView';
      case _ij9k0z9z.TaxSummaryWalletView():
        return 'TaxSummaryWalletView';
      case _i6dj6ji0.TransactionRule():
        return 'TransactionRule';
      case _ibzcfs2k.ImportResult():
        return 'ImportResult';
      case _isp6bezg.ImportRow():
        return 'ImportRow';
      case _igokbqfh.ReconcileResult():
        return 'ReconcileResult';
      case _iqhl4hru.Transaction():
        return 'Transaction';
      case _i4fvctax.TransactionFlag():
        return 'TransactionFlag';
      case _ipd1rac6.TransactionInput():
        return 'TransactionInput';
      case _ioneruif.TransactionKind():
        return 'TransactionKind';
      case _ipio7ws3.TransactionLine():
        return 'TransactionLine';
      case _imsv7m6w.TransactionLineInput():
        return 'TransactionLineInput';
      case _i7f3q91r.TransactionPage():
        return 'TransactionPage';
      case _ioinkgwn.TransactionQuery():
        return 'TransactionQuery';
      case _i3rynkdl.TransactionStatus():
        return 'TransactionStatus';
      case _ilixdhed.TransactionView():
        return 'TransactionView';
      case _ign516jt.Transfer():
        return 'Transfer';
      case _iah0rmrk.TransferInput():
        return 'TransferInput';
      case _i3n9n3ej.TransferPeerView():
        return 'TransferPeerView';
      case _iw6q2afx.AssetPrice():
        return 'AssetPrice';
      case _iq0sbxsc.HoldingPosition():
        return 'HoldingPosition';
      case _i6j30n20.PriceQuality():
        return 'PriceQuality';
      case _iu1a5mev.PriceSource():
        return 'PriceSource';
      case _i4uehszw.SpamVerdict():
        return 'SpamVerdict';
      case _ilu5i0rn.Wallet():
        return 'Wallet';
      case _iqqppnaa.WalletHolding():
        return 'WalletHolding';
      case _i73xhbar.WalletNetworkState():
        return 'WalletNetworkState';
      case _iuw2colh.WalletPreview():
        return 'WalletPreview';
      case _icbqx9y3.WalletPreviewNetwork():
        return 'WalletPreviewNetwork';
      case _iq3dotek.WalletPreviewRateWindow():
        return 'WalletPreviewRateWindow';
      case _ipdq2p58.WalletSyncResult():
        return 'WalletSyncResult';
      case _ivsmsmw6.WalletTaxYearSummary():
        return 'WalletTaxYearSummary';
      case _i6m1jx15.WalletTransaction():
        return 'WalletTransaction';
    }
    className = _iais.Protocol().getClassNameForObject(data);
    if (className != null) {
      return className.contains('.')
          ? className
          : 'serverpod_auth_idp.$className';
    }
    className = _iacs.Protocol().getClassNameForObject(data);
    if (className != null) {
      return className.contains('.')
          ? className
          : 'serverpod_auth_core.$className';
    }
    className = _ifz8weqz.Protocol().getClassNameForObject(data);
    if (className != null) {
      return className.contains('.') ? className : 'openbudget_core.$className';
    }
    className = _isp.Protocol().getClassNameForObject(data);
    if (className != null) {
      return className.contains('.') ? className : 'serverpod.$className';
    }
    return null;
  }

  @override
  dynamic deserializeByClassName(Map<String, dynamic> data) {
    var dataClassName = data['className'];
    if (dataClassName is! String) {
      return super.deserializeByClassName(data);
    }
    if (dataClassName == 'Account') {
      return deserialize<_iz2jf14v.Account>(data['data']);
    }
    if (dataClassName == 'AccountBalancesView') {
      return deserialize<_i53yl4yp.AccountBalancesView>(data['data']);
    }
    if (dataClassName == 'AccountValuation') {
      return deserialize<_i87oqvv1.AccountValuation>(data['data']);
    }
    if (dataClassName == 'ValuationSource') {
      return deserialize<_ig9cy6ku.ValuationSource>(data['data']);
    }
    if (dataClassName == 'AgentCitation') {
      return deserialize<_i8g2gx4m.AgentCitation>(data['data']);
    }
    if (dataClassName == 'AgentConversation') {
      return deserialize<_isfmgqgu.AgentConversation>(data['data']);
    }
    if (dataClassName == 'AgentEvent') {
      return deserialize<_i769eo9u.AgentEvent>(data['data']);
    }
    if (dataClassName == 'AgentEventKind') {
      return deserialize<_iyhb15ax.AgentEventKind>(data['data']);
    }
    if (dataClassName == 'AgentMessage') {
      return deserialize<_inwxyid7.AgentMessage>(data['data']);
    }
    if (dataClassName == 'AgentMessageRole') {
      return deserialize<_iy2njbiw.AgentMessageRole>(data['data']);
    }
    if (dataClassName == 'AgentProposal') {
      return deserialize<_iqh65hzq.AgentProposal>(data['data']);
    }
    if (dataClassName == 'AgentProposalKind') {
      return deserialize<_idxyy01n.AgentProposalKind>(data['data']);
    }
    if (dataClassName == 'AgentProposalStatus') {
      return deserialize<_iksk16ej.AgentProposalStatus>(data['data']);
    }
    if (dataClassName == 'AgentProvider') {
      return deserialize<_ic667156.AgentProvider>(data['data']);
    }
    if (dataClassName == 'AgentProviderSettings') {
      return deserialize<_ipqgbdtd.AgentProviderSettings>(data['data']);
    }
    if (dataClassName == 'AgentProviderSettingsView') {
      return deserialize<_i0760q1h.AgentProviderSettingsView>(data['data']);
    }
    if (dataClassName == 'AgentUsagePurpose') {
      return deserialize<_i4sa9v23.AgentUsagePurpose>(data['data']);
    }
    if (dataClassName == 'AgentUsageRecord') {
      return deserialize<_igo4k2bu.AgentUsageRecord>(data['data']);
    }
    if (dataClassName == 'AgentUsageReservation') {
      return deserialize<_ivok33cy.AgentUsageReservation>(data['data']);
    }
    if (dataClassName == 'AgentUsageReservationState') {
      return deserialize<_iw3znqik.AgentUsageReservationState>(data['data']);
    }
    if (dataClassName == 'AgentUsageView') {
      return deserialize<_ipqjijih.AgentUsageView>(data['data']);
    }
    if (dataClassName == 'AgentAccessToken') {
      return deserialize<_i8betnj7.AgentAccessToken>(data['data']);
    }
    if (dataClassName == 'AgentAccessTokenCreated') {
      return deserialize<_iis6jewo.AgentAccessTokenCreated>(data['data']);
    }
    if (dataClassName == 'AgentAccessTokenView') {
      return deserialize<_i4mcrc97.AgentAccessTokenView>(data['data']);
    }
    if (dataClassName == 'AgentAccessLevel') {
      return deserialize<_ijwp5oh1.AgentAccessLevel>(data['data']);
    }
    if (dataClassName == 'AgentConnectionView') {
      return deserialize<_iv8rgh56.AgentConnectionView>(data['data']);
    }
    if (dataClassName == 'AgentOAuthClient') {
      return deserialize<_iqz7b7iz.AgentOAuthClient>(data['data']);
    }
    if (dataClassName == 'AgentOAuthConsentView') {
      return deserialize<_iuu4nkml.AgentOAuthConsentView>(data['data']);
    }
    if (dataClassName == 'AgentOAuthDecision') {
      return deserialize<_ij3qsi27.AgentOAuthDecision>(data['data']);
    }
    if (dataClassName == 'AgentOAuthGrant') {
      return deserialize<_ics6i9qq.AgentOAuthGrant>(data['data']);
    }
    if (dataClassName == 'AgentOAuthRegistration') {
      return deserialize<_i0r4x05k.AgentOAuthRegistration>(data['data']);
    }
    if (dataClassName == 'AgentOAuthRequest') {
      return deserialize<_ijin0210.AgentOAuthRequest>(data['data']);
    }
    if (dataClassName == 'AgentView') {
      return deserialize<_iufeehk4.AgentView>(data['data']);
    }
    if (dataClassName == 'AgentViewDocument') {
      return deserialize<_i09068cv.AgentViewDocument>(data['data']);
    }
    if (dataClassName == 'AuditAction') {
      return deserialize<_iqje9mi5.AuditAction>(data['data']);
    }
    if (dataClassName == 'AuditEvent') {
      return deserialize<_ijhj7cd7.AuditEvent>(data['data']);
    }
    if (dataClassName == 'AuditSubject') {
      return deserialize<_i2sn5a56.AuditSubject>(data['data']);
    }
    if (dataClassName == 'Entitlement') {
      return deserialize<_iq2w1sa5.Entitlement>(data['data']);
    }
    if (dataClassName == 'EntitlementSource') {
      return deserialize<_ipnf4x0i.EntitlementSource>(data['data']);
    }
    if (dataClassName == 'EntitlementStatus') {
      return deserialize<_imqwzx9j.EntitlementStatus>(data['data']);
    }
    if (dataClassName == 'SolanaBillingChallenge') {
      return deserialize<_iw7l0hzr.SolanaBillingChallenge>(data['data']);
    }
    if (dataClassName == 'SolanaPlanView') {
      return deserialize<_iwxkomal.SolanaPlanView>(data['data']);
    }
    if (dataClassName == 'StripeCustomer') {
      return deserialize<_in1nt6tx.StripeCustomer>(data['data']);
    }
    if (dataClassName == 'AllocationInput') {
      return deserialize<_iouaddet.AllocationInput>(data['data']);
    }
    if (dataClassName == 'BudgetMonthSummary') {
      return deserialize<_ixyov90t.BudgetMonthSummary>(data['data']);
    }
    if (dataClassName == 'BudgetMonthView') {
      return deserialize<_ihanl5km.BudgetMonthView>(data['data']);
    }
    if (dataClassName == 'EnvelopeMonthView') {
      return deserialize<_ii8h2sft.EnvelopeMonthView>(data['data']);
    }
    if (dataClassName == 'BudgetTemplate') {
      return deserialize<_i01fne9j.BudgetTemplate>(data['data']);
    }
    if (dataClassName == 'BudgetTemplateLine') {
      return deserialize<_iagnrffn.BudgetTemplateLine>(data['data']);
    }
    if (dataClassName == 'Category') {
      return deserialize<_iwxpkdmg.Category>(data['data']);
    }
    if (dataClassName == 'Confidence') {
      return deserialize<_i4zfq652.Confidence>(data['data']);
    }
    if (dataClassName == 'SyncStatus') {
      return deserialize<_iynfhhr3.SyncStatus>(data['data']);
    }
    if (dataClassName == 'DataImport') {
      return deserialize<_ifkkj8i4.DataImport>(data['data']);
    }
    if (dataClassName == 'DataImportAccountView') {
      return deserialize<_ioc0mxum.DataImportAccountView>(data['data']);
    }
    if (dataClassName == 'DataImportBlob') {
      return deserialize<_ilr4dxr8.DataImportBlob>(data['data']);
    }
    if (dataClassName == 'DataImportLink') {
      return deserialize<_ivweouxc.DataImportLink>(data['data']);
    }
    if (dataClassName == 'DataImportNote') {
      return deserialize<_iwmwzzqo.DataImportNote>(data['data']);
    }
    if (dataClassName == 'DataImportProgress') {
      return deserialize<_iyla2pog.DataImportProgress>(data['data']);
    }
    if (dataClassName == 'DataImportSource') {
      return deserialize<_in514vlh.DataImportSource>(data['data']);
    }
    if (dataClassName == 'DataImportStatus') {
      return deserialize<_i7poheen.DataImportStatus>(data['data']);
    }
    if (dataClassName == 'DataImportSummary') {
      return deserialize<_iilszce7.DataImportSummary>(data['data']);
    }
    if (dataClassName == 'YnabPlanChoice') {
      return deserialize<_i0pgdgto.YnabPlanChoice>(data['data']);
    }
    if (dataClassName == 'YnabPlanList') {
      return deserialize<_i8zowsb0.YnabPlanList>(data['data']);
    }
    if (dataClassName == 'ChangeScope') {
      return deserialize<_i03vgs6n.ChangeScope>(data['data']);
    }
    if (dataClassName == 'Entity') {
      return deserialize<_iamyw1yn.Entity>(data['data']);
    }
    if (dataClassName == 'EntityChangedEvent') {
      return deserialize<_is12mxpv.EntityChangedEvent>(data['data']);
    }
    if (dataClassName == 'EntitySummaryView') {
      return deserialize<_ihqn2h4c.EntitySummaryView>(data['data']);
    }
    if (dataClassName == 'EnvelopeGoal') {
      return deserialize<_ifl4yivq.EnvelopeGoal>(data['data']);
    }
    if (dataClassName == 'EnvelopeGoalKind') {
      return deserialize<_i61aeoqs.EnvelopeGoalKind>(data['data']);
    }
    if (dataClassName == 'Envelope') {
      return deserialize<_ikt21dfw.Envelope>(data['data']);
    }
    if (dataClassName == 'AgentAllowanceExhaustedException') {
      return deserialize<_iozei2bz.AgentAllowanceExhaustedException>(
        data['data'],
      );
    }
    if (dataClassName == 'AgentProviderException') {
      return deserialize<_iurccglg.AgentProviderException>(data['data']);
    }
    if (dataClassName == 'AgentProviderUnavailableException') {
      return deserialize<_i6p28blo.AgentProviderUnavailableException>(
        data['data'],
      );
    }
    if (dataClassName == 'AuthenticationRequiredException') {
      return deserialize<_io2kod1y.AuthenticationRequiredException>(
        data['data'],
      );
    }
    if (dataClassName == 'BillingProviderException') {
      return deserialize<_i9zkhl6f.BillingProviderException>(data['data']);
    }
    if (dataClassName == 'BillingRailUnavailableException') {
      return deserialize<_i5kq7itn.BillingRailUnavailableException>(
        data['data'],
      );
    }
    if (dataClassName == 'EntitlementRequiredException') {
      return deserialize<_ik3lny6q.EntitlementRequiredException>(data['data']);
    }
    if (dataClassName == 'ForbiddenException') {
      return deserialize<_iha6yc5u.ForbiddenException>(data['data']);
    }
    if (dataClassName == 'FxRateUnavailableException') {
      return deserialize<_if5umnl3.FxRateUnavailableException>(data['data']);
    }
    if (dataClassName == 'JournalDraftChangedException') {
      return deserialize<_i2i3p91c.JournalDraftChangedException>(data['data']);
    }
    if (dataClassName == 'NotFoundException') {
      return deserialize<_izob2ctl.NotFoundException>(data['data']);
    }
    if (dataClassName == 'TaxRulesUnavailableException') {
      return deserialize<_i4yu9vcq.TaxRulesUnavailableException>(data['data']);
    }
    if (dataClassName == 'ValidationException') {
      return deserialize<_igpdbyom.ValidationException>(data['data']);
    }
    if (dataClassName == 'WalletPreviewRateLimitedException') {
      return deserialize<_i4nmh6wd.WalletPreviewRateLimitedException>(
        data['data'],
      );
    }
    if (dataClassName == 'FxBackfillFutureCallFetchModel') {
      return deserialize<_iuflqeka.FxBackfillFutureCallFetchModel>(
        data['data'],
      );
    }
    if (dataClassName == 'FxLatestSnapshot') {
      return deserialize<_i8cxakqz.FxLatestSnapshot>(data['data']);
    }
    if (dataClassName == 'FxProvider') {
      return deserialize<_ifsg8hc8.FxProvider>(data['data']);
    }
    if (dataClassName == 'FxQuoteView') {
      return deserialize<_i8bj7347.FxQuoteView>(data['data']);
    }
    if (dataClassName == 'FxRate') {
      return deserialize<_i46rvf1t.FxRate>(data['data']);
    }
    if (dataClassName == 'FxRateQuote') {
      return deserialize<_i15udi7x.FxRateQuote>(data['data']);
    }
    if (dataClassName == 'GoalAdjustmentView') {
      return deserialize<_idawswl5.GoalAdjustmentView>(data['data']);
    }
    if (dataClassName == 'GoalIllustrationView') {
      return deserialize<_ilbew294.GoalIllustrationView>(data['data']);
    }
    if (dataClassName == 'GoalInputView') {
      return deserialize<_iyudl84j.GoalInputView>(data['data']);
    }
    if (dataClassName == 'GoalPlanRequest') {
      return deserialize<_iwzo9jpi.GoalPlanRequest>(data['data']);
    }
    if (dataClassName == 'GoalPlanView') {
      return deserialize<_ijwnnn4s.GoalPlanView>(data['data']);
    }
    if (dataClassName == 'GoalSourceView') {
      return deserialize<_iekkgp9q.GoalSourceView>(data['data']);
    }
    if (dataClassName == 'GoalStartView') {
      return deserialize<_ikln8egz.GoalStartView>(data['data']);
    }
    if (dataClassName == 'GoalSuggestionView') {
      return deserialize<_ifxkkcvq.GoalSuggestionView>(data['data']);
    }
    if (dataClassName == 'GoalTemplateView') {
      return deserialize<_in12f4ex.GoalTemplateView>(data['data']);
    }
    if (dataClassName == 'IncomeIdeaView') {
      return deserialize<_ii4xxxef.IncomeIdeaView>(data['data']);
    }
    if (dataClassName == 'IncomeIdeasView') {
      return deserialize<_iinxg4w7.IncomeIdeasView>(data['data']);
    }
    if (dataClassName == 'LifeGoal') {
      return deserialize<_i629rbc4.LifeGoal>(data['data']);
    }
    if (dataClassName == 'LifeGoalKind') {
      return deserialize<_igjfd3zu.LifeGoalKind>(data['data']);
    }
    if (dataClassName == 'LifeGoalView') {
      return deserialize<_i2pfdkbh.LifeGoalView>(data['data']);
    }
    if (dataClassName == 'PayBenchmarkView') {
      return deserialize<_i2mb1wlt.PayBenchmarkView>(data['data']);
    }
    if (dataClassName == 'SpendingQuestionView') {
      return deserialize<_i1zxd9tk.SpendingQuestionView>(data['data']);
    }
    if (dataClassName == 'BigCostOutcomeView') {
      return deserialize<_ij92xyhg.BigCostOutcomeView>(data['data']);
    }
    if (dataClassName == 'ImagineChangeKind') {
      return deserialize<_idiirwo5.ImagineChangeKind>(data['data']);
    }
    if (dataClassName == 'ImagineChoiceView') {
      return deserialize<_ib3d4r3h.ImagineChoiceView>(data['data']);
    }
    if (dataClassName == 'ImagineIdeaView') {
      return deserialize<_iuz810ds.ImagineIdeaView>(data['data']);
    }
    if (dataClassName == 'ImagineInputView') {
      return deserialize<_ihuj3vhi.ImagineInputView>(data['data']);
    }
    if (dataClassName == 'ImagineRequest') {
      return deserialize<_i09en1d1.ImagineRequest>(data['data']);
    }
    if (dataClassName == 'ImagineSourceView') {
      return deserialize<_iyhanjym.ImagineSourceView>(data['data']);
    }
    if (dataClassName == 'ImagineStartView') {
      return deserialize<_i4xkrujn.ImagineStartView>(data['data']);
    }
    if (dataClassName == 'ImagineWorkKind') {
      return deserialize<_i8mm9rke.ImagineWorkKind>(data['data']);
    }
    if (dataClassName == 'ImaginedBudgetLineView') {
      return deserialize<_il7d0tzo.ImaginedBudgetLineView>(data['data']);
    }
    if (dataClassName == 'ImaginedChangeInput') {
      return deserialize<_izov5ds2.ImaginedChangeInput>(data['data']);
    }
    if (dataClassName == 'ImaginedFutureView') {
      return deserialize<_i4nrenbm.ImaginedFutureView>(data['data']);
    }
    if (dataClassName == 'ImaginedScenario') {
      return deserialize<_iq8v6nbp.ImaginedScenario>(data['data']);
    }
    if (dataClassName == 'ImaginedYearView') {
      return deserialize<_ieh0yveh.ImaginedYearView>(data['data']);
    }
    if (dataClassName == 'TakeHomeLineView') {
      return deserialize<_ird5tc3p.TakeHomeLineView>(data['data']);
    }
    if (dataClassName == 'TakeHomeView') {
      return deserialize<_ivnlubr4.TakeHomeView>(data['data']);
    }
    if (dataClassName == 'Institution') {
      return deserialize<_ikgmcjq7.Institution>(data['data']);
    }
    if (dataClassName == 'InstitutionLocation') {
      return deserialize<_iclizrec.InstitutionLocation>(data['data']);
    }
    if (dataClassName == 'Contact') {
      return deserialize<_irktx9wy.Contact>(data['data']);
    }
    if (dataClassName == 'ContactInput') {
      return deserialize<_ieo52hxk.ContactInput>(data['data']);
    }
    if (dataClassName == 'ExpectedInvoiceIncomeView') {
      return deserialize<_i90qtcko.ExpectedInvoiceIncomeView>(data['data']);
    }
    if (dataClassName == 'Invoice') {
      return deserialize<_ito1mt8v.Invoice>(data['data']);
    }
    if (dataClassName == 'InvoiceCurrencyTotalView') {
      return deserialize<_iboc36sz.InvoiceCurrencyTotalView>(data['data']);
    }
    if (dataClassName == 'InvoiceDelivery') {
      return deserialize<_icczakah.InvoiceDelivery>(data['data']);
    }
    if (dataClassName == 'InvoiceDeliveryKind') {
      return deserialize<_iuovx7io.InvoiceDeliveryKind>(data['data']);
    }
    if (dataClassName == 'InvoiceDisplayState') {
      return deserialize<_ifje9e7g.InvoiceDisplayState>(data['data']);
    }
    if (dataClassName == 'InvoiceDraftInput') {
      return deserialize<_ifpoms2i.InvoiceDraftInput>(data['data']);
    }
    if (dataClassName == 'InvoiceLine') {
      return deserialize<_ip0bsqst.InvoiceLine>(data['data']);
    }
    if (dataClassName == 'InvoiceLineInput') {
      return deserialize<_i0iogayq.InvoiceLineInput>(data['data']);
    }
    if (dataClassName == 'InvoiceLineTaxKind') {
      return deserialize<_iiutgdz3.InvoiceLineTaxKind>(data['data']);
    }
    if (dataClassName == 'InvoiceListItem') {
      return deserialize<_ihl8cxh6.InvoiceListItem>(data['data']);
    }
    if (dataClassName == 'InvoiceListView') {
      return deserialize<_izc8j32w.InvoiceListView>(data['data']);
    }
    if (dataClassName == 'InvoicePayment') {
      return deserialize<_inch4yaj.InvoicePayment>(data['data']);
    }
    if (dataClassName == 'InvoiceProfile') {
      return deserialize<_iuf7ady8.InvoiceProfile>(data['data']);
    }
    if (dataClassName == 'InvoiceProfileInput') {
      return deserialize<_i4ohtbm3.InvoiceProfileInput>(data['data']);
    }
    if (dataClassName == 'InvoiceProfileView') {
      return deserialize<_ieagfwzz.InvoiceProfileView>(data['data']);
    }
    if (dataClassName == 'InvoiceSource') {
      return deserialize<_iis47blz.InvoiceSource>(data['data']);
    }
    if (dataClassName == 'InvoiceStatus') {
      return deserialize<_it9d6hm1.InvoiceStatus>(data['data']);
    }
    if (dataClassName == 'InvoiceTaxRoundingMethod') {
      return deserialize<_ixlwp6px.InvoiceTaxRoundingMethod>(data['data']);
    }
    if (dataClassName == 'InvoiceTaxSummaryView') {
      return deserialize<_isoresp1.InvoiceTaxSummaryView>(data['data']);
    }
    if (dataClassName == 'InvoiceView') {
      return deserialize<_ijzylexe.InvoiceView>(data['data']);
    }
    if (dataClassName == 'Journal') {
      return deserialize<_iqqjzj2w.Journal>(data['data']);
    }
    if (dataClassName == 'JournalDraftConfirmation') {
      return deserialize<_ir2x9nup.JournalDraftConfirmation>(data['data']);
    }
    if (dataClassName == 'JournalLine') {
      return deserialize<_i6l0fo54.JournalLine>(data['data']);
    }
    if (dataClassName == 'JournalLineInput') {
      return deserialize<_id7zp91q.JournalLineInput>(data['data']);
    }
    if (dataClassName == 'LedgerAccount') {
      return deserialize<_ivazbnnp.LedgerAccount>(data['data']);
    }
    if (dataClassName == 'LedgerPeriodLock') {
      return deserialize<_i7t4btg4.LedgerPeriodLock>(data['data']);
    }
    if (dataClassName == 'TrialBalanceRowView') {
      return deserialize<_i5gsx3ds.TrialBalanceRowView>(data['data']);
    }
    if (dataClassName == 'TrialBalanceView') {
      return deserialize<_i7q128aw.TrialBalanceView>(data['data']);
    }
    if (dataClassName == 'EntityInvite') {
      return deserialize<_it063edt.EntityInvite>(data['data']);
    }
    if (dataClassName == 'EntityInviteCreated') {
      return deserialize<_i8sv94iu.EntityInviteCreated>(data['data']);
    }
    if (dataClassName == 'EntityInvitePreview') {
      return deserialize<_irsb8bau.EntityInvitePreview>(data['data']);
    }
    if (dataClassName == 'EntityInviteView') {
      return deserialize<_i4ixpnmw.EntityInviteView>(data['data']);
    }
    if (dataClassName == 'EntityMember') {
      return deserialize<_i13bpocy.EntityMember>(data['data']);
    }
    if (dataClassName == 'EntityMemberView') {
      return deserialize<_iiz42416.EntityMemberView>(data['data']);
    }
    if (dataClassName == 'EntityRole') {
      return deserialize<_iu532oub.EntityRole>(data['data']);
    }
    if (dataClassName == 'MonthlyAllocation') {
      return deserialize<_igdgld5u.MonthlyAllocation>(data['data']);
    }
    if (dataClassName == 'FineReviewCurrencyView') {
      return deserialize<_itjvsy9x.FineReviewCurrencyView>(data['data']);
    }
    if (dataClassName == 'FineReviewLineView') {
      return deserialize<_iyx840oh.FineReviewLineView>(data['data']);
    }
    if (dataClassName == 'FineReviewView') {
      return deserialize<_imxwk3jt.FineReviewView>(data['data']);
    }
    if (dataClassName == 'Notice') {
      return deserialize<_is7ha23q.Notice>(data['data']);
    }
    if (dataClassName == 'NoticeDraft') {
      return deserialize<_i96lg6oj.NoticeDraft>(data['data']);
    }
    if (dataClassName == 'Payee') {
      return deserialize<_ignezpci.Payee>(data['data']);
    }
    if (dataClassName == 'PlaidConnection') {
      return deserialize<_i1vmvtrm.PlaidConnection>(data['data']);
    }
    if (dataClassName == 'PrivateAiStatus') {
      return deserialize<_ikix5u8n.PrivateAiStatus>(data['data']);
    }
    if (dataClassName == 'PrivateGuide') {
      return deserialize<_i1bis6rt.PrivateGuide>(data['data']);
    }
    if (dataClassName == 'ProjectDraft') {
      return deserialize<_izdveuq1.ProjectDraft>(data['data']);
    }
    if (dataClassName == 'PurchaseDecision') {
      return deserialize<_iihbx3e0.PurchaseDecision>(data['data']);
    }
    if (dataClassName == 'PurchaseReference') {
      return deserialize<_is2plg7u.PurchaseReference>(data['data']);
    }
    if (dataClassName == 'CarFinanceType') {
      return deserialize<_i4nn7aei.CarFinanceType>(data['data']);
    }
    if (dataClassName == 'CarOptionInput') {
      return deserialize<_izfz06qu.CarOptionInput>(data['data']);
    }
    if (dataClassName == 'CarOptionView') {
      return deserialize<_icz5q7ga.CarOptionView>(data['data']);
    }
    if (dataClassName == 'CarPlanRequest') {
      return deserialize<_i5ydv691.CarPlanRequest>(data['data']);
    }
    if (dataClassName == 'CarPlanView') {
      return deserialize<_il3cvcn4.CarPlanView>(data['data']);
    }
    if (dataClassName == 'EquityPointView') {
      return deserialize<_ixabveh2.EquityPointView>(data['data']);
    }
    if (dataClassName == 'GrowthCaseView') {
      return deserialize<_i979ko1h.GrowthCaseView>(data['data']);
    }
    if (dataClassName == 'HomeBuyerType') {
      return deserialize<_ioqywhyt.HomeBuyerType>(data['data']);
    }
    if (dataClassName == 'HomePlanRequest') {
      return deserialize<_i78n6aiq.HomePlanRequest>(data['data']);
    }
    if (dataClassName == 'HomePlanView') {
      return deserialize<_ij05ws5f.HomePlanView>(data['data']);
    }
    if (dataClassName == 'HousePriceTrendView') {
      return deserialize<_i8gtg4qz.HousePriceTrendView>(data['data']);
    }
    if (dataClassName == 'LifePreference') {
      return deserialize<_iwqk2tdt.LifePreference>(data['data']);
    }
    if (dataClassName == 'LifePreferenceTopic') {
      return deserialize<_i5peq1ex.LifePreferenceTopic>(data['data']);
    }
    if (dataClassName == 'MortgageRepayment') {
      return deserialize<_iz099vkq.MortgageRepayment>(data['data']);
    }
    if (dataClassName == 'PlanCheckView') {
      return deserialize<_imjs2tlg.PlanCheckView>(data['data']);
    }
    if (dataClassName == 'PlanCutView') {
      return deserialize<_icofyg6a.PlanCutView>(data['data']);
    }
    if (dataClassName == 'PlanMonthView') {
      return deserialize<_i5ormlco.PlanMonthView>(data['data']);
    }
    if (dataClassName == 'PlanSourceView') {
      return deserialize<_iyfyb9wr.PlanSourceView>(data['data']);
    }
    if (dataClassName == 'PurchaseReasonInput') {
      return deserialize<_i30oj5nz.PurchaseReasonInput>(data['data']);
    }
    if (dataClassName == 'PurchaseWhatIfView') {
      return deserialize<_ii8b7mab.PurchaseWhatIfView>(data['data']);
    }
    if (dataClassName == 'RentBuyPointView') {
      return deserialize<_iejetk6y.RentBuyPointView>(data['data']);
    }
    if (dataClassName == 'WeighedReasonView') {
      return deserialize<_itj5zk3r.WeighedReasonView>(data['data']);
    }
    if (dataClassName == 'DocumentLink') {
      return deserialize<_ip5o2cwz.DocumentLink>(data['data']);
    }
    if (dataClassName == 'DocumentLinkView') {
      return deserialize<_iuncjqc9.DocumentLinkView>(data['data']);
    }
    if (dataClassName == 'DocumentReading') {
      return deserialize<_ircl2kf6.DocumentReading>(data['data']);
    }
    if (dataClassName == 'DocumentSuggestion') {
      return deserialize<_inylos9v.DocumentSuggestion>(data['data']);
    }
    if (dataClassName == 'InboxReceipt') {
      return deserialize<_i040jp58.InboxReceipt>(data['data']);
    }
    if (dataClassName == 'ReceiptAttachment') {
      return deserialize<_it5m4ofp.ReceiptAttachment>(data['data']);
    }
    if (dataClassName == 'ReceiptReview') {
      return deserialize<_iuhpjei8.ReceiptReview>(data['data']);
    }
    if (dataClassName == 'ReceiptSuggestions') {
      return deserialize<_iumxv1y0.ReceiptSuggestions>(data['data']);
    }
    if (dataClassName == 'ReceiptSummary') {
      return deserialize<_ifyspefa.ReceiptSummary>(data['data']);
    }
    if (dataClassName == 'ReceiptUpload') {
      return deserialize<_ibo9yrww.ReceiptUpload>(data['data']);
    }
    if (dataClassName == 'RecurringTransaction') {
      return deserialize<_i9is7zb8.RecurringTransaction>(data['data']);
    }
    if (dataClassName == 'CryptoBreakdownGrouping') {
      return deserialize<_i9t71w04.CryptoBreakdownGrouping>(data['data']);
    }
    if (dataClassName == 'CryptoBreakdownRow') {
      return deserialize<_id3mj5jh.CryptoBreakdownRow>(data['data']);
    }
    if (dataClassName == 'CryptoBreakdownView') {
      return deserialize<_ivz6et46.CryptoBreakdownView>(data['data']);
    }
    if (dataClassName == 'NetWorthAccountRow') {
      return deserialize<_ieg4kkwo.NetWorthAccountRow>(data['data']);
    }
    if (dataClassName == 'NetWorthCurrencyRow') {
      return deserialize<_if6ke1e2.NetWorthCurrencyRow>(data['data']);
    }
    if (dataClassName == 'NetWorthEntityRow') {
      return deserialize<_i2p47r1m.NetWorthEntityRow>(data['data']);
    }
    if (dataClassName == 'NetWorthGranularity') {
      return deserialize<_iiyi1fdi.NetWorthGranularity>(data['data']);
    }
    if (dataClassName == 'NetWorthHistoryView') {
      return deserialize<_izpykydm.NetWorthHistoryView>(data['data']);
    }
    if (dataClassName == 'NetWorthPoint') {
      return deserialize<_ihwosu5p.NetWorthPoint>(data['data']);
    }
    if (dataClassName == 'NetWorthView') {
      return deserialize<_idk5va87.NetWorthView>(data['data']);
    }
    if (dataClassName == 'ReportGrouping') {
      return deserialize<_ijpgwwdu.ReportGrouping>(data['data']);
    }
    if (dataClassName == 'SpendingRow') {
      return deserialize<_ikppksh7.SpendingRow>(data['data']);
    }
    if (dataClassName == 'UserSettings') {
      return deserialize<_i99f9doz.UserSettings>(data['data']);
    }
    if (dataClassName == 'TaxBandSliceView') {
      return deserialize<_ic4zfx3b.TaxBandSliceView>(data['data']);
    }
    if (dataClassName == 'TaxCategoryView') {
      return deserialize<_iv5oayw3.TaxCategoryView>(data['data']);
    }
    if (dataClassName == 'TaxDeadlineView') {
      return deserialize<_i63eatye.TaxDeadlineView>(data['data']);
    }
    if (dataClassName == 'TaxFigureView') {
      return deserialize<_ixm9q9lk.TaxFigureView>(data['data']);
    }
    if (dataClassName == 'TaxLiabilityView') {
      return deserialize<_ivss6b81.TaxLiabilityView>(data['data']);
    }
    if (dataClassName == 'TaxOpportunityView') {
      return deserialize<_iuft4v7q.TaxOpportunityView>(data['data']);
    }
    if (dataClassName == 'TaxProfileRecord') {
      return deserialize<_i20z9jax.TaxProfileRecord>(data['data']);
    }
    if (dataClassName == 'TaxReportLineView') {
      return deserialize<_i6llsezf.TaxReportLineView>(data['data']);
    }
    if (dataClassName == 'TaxReportView') {
      return deserialize<_inb54q20.TaxReportView>(data['data']);
    }
    if (dataClassName == 'TaxRuleCaveatView') {
      return deserialize<_i97pej5a.TaxRuleCaveatView>(data['data']);
    }
    if (dataClassName == 'TaxSummaryCategoryTotalView') {
      return deserialize<_ilbx4erh.TaxSummaryCategoryTotalView>(data['data']);
    }
    if (dataClassName == 'TaxSummaryFxNoteView') {
      return deserialize<_iok5qj2e.TaxSummaryFxNoteView>(data['data']);
    }
    if (dataClassName == 'TaxSummarySalesTaxQuarterView') {
      return deserialize<_it9yyajv.TaxSummarySalesTaxQuarterView>(data['data']);
    }
    if (dataClassName == 'TaxSummarySalesTaxRateView') {
      return deserialize<_iabhnw50.TaxSummarySalesTaxRateView>(data['data']);
    }
    if (dataClassName == 'TaxSummaryView') {
      return deserialize<_i5jsilqj.TaxSummaryView>(data['data']);
    }
    if (dataClassName == 'TaxSummaryWalletView') {
      return deserialize<_ij9k0z9z.TaxSummaryWalletView>(data['data']);
    }
    if (dataClassName == 'TransactionRule') {
      return deserialize<_i6dj6ji0.TransactionRule>(data['data']);
    }
    if (dataClassName == 'ImportResult') {
      return deserialize<_ibzcfs2k.ImportResult>(data['data']);
    }
    if (dataClassName == 'ImportRow') {
      return deserialize<_isp6bezg.ImportRow>(data['data']);
    }
    if (dataClassName == 'ReconcileResult') {
      return deserialize<_igokbqfh.ReconcileResult>(data['data']);
    }
    if (dataClassName == 'Transaction') {
      return deserialize<_iqhl4hru.Transaction>(data['data']);
    }
    if (dataClassName == 'TransactionFlag') {
      return deserialize<_i4fvctax.TransactionFlag>(data['data']);
    }
    if (dataClassName == 'TransactionInput') {
      return deserialize<_ipd1rac6.TransactionInput>(data['data']);
    }
    if (dataClassName == 'TransactionKind') {
      return deserialize<_ioneruif.TransactionKind>(data['data']);
    }
    if (dataClassName == 'TransactionLine') {
      return deserialize<_ipio7ws3.TransactionLine>(data['data']);
    }
    if (dataClassName == 'TransactionLineInput') {
      return deserialize<_imsv7m6w.TransactionLineInput>(data['data']);
    }
    if (dataClassName == 'TransactionPage') {
      return deserialize<_i7f3q91r.TransactionPage>(data['data']);
    }
    if (dataClassName == 'TransactionQuery') {
      return deserialize<_ioinkgwn.TransactionQuery>(data['data']);
    }
    if (dataClassName == 'TransactionStatus') {
      return deserialize<_i3rynkdl.TransactionStatus>(data['data']);
    }
    if (dataClassName == 'TransactionView') {
      return deserialize<_ilixdhed.TransactionView>(data['data']);
    }
    if (dataClassName == 'Transfer') {
      return deserialize<_ign516jt.Transfer>(data['data']);
    }
    if (dataClassName == 'TransferInput') {
      return deserialize<_iah0rmrk.TransferInput>(data['data']);
    }
    if (dataClassName == 'TransferPeerView') {
      return deserialize<_i3n9n3ej.TransferPeerView>(data['data']);
    }
    if (dataClassName == 'AssetPrice') {
      return deserialize<_iw6q2afx.AssetPrice>(data['data']);
    }
    if (dataClassName == 'HoldingPosition') {
      return deserialize<_iq0sbxsc.HoldingPosition>(data['data']);
    }
    if (dataClassName == 'PriceQuality') {
      return deserialize<_i6j30n20.PriceQuality>(data['data']);
    }
    if (dataClassName == 'PriceSource') {
      return deserialize<_iu1a5mev.PriceSource>(data['data']);
    }
    if (dataClassName == 'SpamVerdict') {
      return deserialize<_i4uehszw.SpamVerdict>(data['data']);
    }
    if (dataClassName == 'Wallet') {
      return deserialize<_ilu5i0rn.Wallet>(data['data']);
    }
    if (dataClassName == 'WalletHolding') {
      return deserialize<_iqqppnaa.WalletHolding>(data['data']);
    }
    if (dataClassName == 'WalletNetworkState') {
      return deserialize<_i73xhbar.WalletNetworkState>(data['data']);
    }
    if (dataClassName == 'WalletPreview') {
      return deserialize<_iuw2colh.WalletPreview>(data['data']);
    }
    if (dataClassName == 'WalletPreviewNetwork') {
      return deserialize<_icbqx9y3.WalletPreviewNetwork>(data['data']);
    }
    if (dataClassName == 'WalletPreviewRateWindow') {
      return deserialize<_iq3dotek.WalletPreviewRateWindow>(data['data']);
    }
    if (dataClassName == 'WalletSyncResult') {
      return deserialize<_ipdq2p58.WalletSyncResult>(data['data']);
    }
    if (dataClassName == 'WalletTaxYearSummary') {
      return deserialize<_ivsmsmw6.WalletTaxYearSummary>(data['data']);
    }
    if (dataClassName == 'WalletTransaction') {
      return deserialize<_i6m1jx15.WalletTransaction>(data['data']);
    }
    if (dataClassName.startsWith('serverpod_auth_idp.')) {
      return _iais.Protocol().deserializeByClassName({
        ...data,
        'className': dataClassName.substring(19),
      });
    }
    if (dataClassName.startsWith('serverpod_auth_core.')) {
      return _iacs.Protocol().deserializeByClassName({
        ...data,
        'className': dataClassName.substring(20),
      });
    }
    if (dataClassName.startsWith('openbudget_core.')) {
      return _ifz8weqz.Protocol().deserializeByClassName({
        ...data,
        'className': dataClassName.substring(16),
      });
    }
    if (dataClassName.startsWith('serverpod.')) {
      return _isp.Protocol().deserializeByClassName({
        ...data,
        'className': dataClassName.substring(10),
      });
    }
    return super.deserializeByClassName(data);
  }

  void _registerHostProtocols() {
    _iais.Protocol().registerHostProtocol('openbudget', this);
    _iacs.Protocol().registerHostProtocol('openbudget', this);
    _ifz8weqz.Protocol().registerHostProtocol('openbudget', this);
  }

  @override
  _is.Table? getTableForType(Type t) {
    {
      var table = _iais.Protocol().getTableForType(t);
      if (table != null) {
        return table;
      }
    }
    {
      var table = _iacs.Protocol().getTableForType(t);
      if (table != null) {
        return table;
      }
    }
    {
      var protocol = _ifz8weqz.Protocol();
      var table = protocol is _is.DatabaseSerializationManager
          ? (protocol as _is.DatabaseSerializationManager).getTableForType(t)
          : null;
      if (table != null) {
        return table;
      }
    }
    {
      var table = _isp.Protocol().getTableForType(t);
      if (table != null) {
        return table;
      }
    }
    switch (t) {
      case _iz2jf14v.Account:
        return _iz2jf14v.Account.t;
      case _i87oqvv1.AccountValuation:
        return _i87oqvv1.AccountValuation.t;
      case _isfmgqgu.AgentConversation:
        return _isfmgqgu.AgentConversation.t;
      case _inwxyid7.AgentMessage:
        return _inwxyid7.AgentMessage.t;
      case _iqh65hzq.AgentProposal:
        return _iqh65hzq.AgentProposal.t;
      case _ipqgbdtd.AgentProviderSettings:
        return _ipqgbdtd.AgentProviderSettings.t;
      case _igo4k2bu.AgentUsageRecord:
        return _igo4k2bu.AgentUsageRecord.t;
      case _ivok33cy.AgentUsageReservation:
        return _ivok33cy.AgentUsageReservation.t;
      case _i8betnj7.AgentAccessToken:
        return _i8betnj7.AgentAccessToken.t;
      case _iqz7b7iz.AgentOAuthClient:
        return _iqz7b7iz.AgentOAuthClient.t;
      case _ics6i9qq.AgentOAuthGrant:
        return _ics6i9qq.AgentOAuthGrant.t;
      case _ijin0210.AgentOAuthRequest:
        return _ijin0210.AgentOAuthRequest.t;
      case _iufeehk4.AgentView:
        return _iufeehk4.AgentView.t;
      case _ijhj7cd7.AuditEvent:
        return _ijhj7cd7.AuditEvent.t;
      case _iq2w1sa5.Entitlement:
        return _iq2w1sa5.Entitlement.t;
      case _iw7l0hzr.SolanaBillingChallenge:
        return _iw7l0hzr.SolanaBillingChallenge.t;
      case _in1nt6tx.StripeCustomer:
        return _in1nt6tx.StripeCustomer.t;
      case _i01fne9j.BudgetTemplate:
        return _i01fne9j.BudgetTemplate.t;
      case _iagnrffn.BudgetTemplateLine:
        return _iagnrffn.BudgetTemplateLine.t;
      case _iwxpkdmg.Category:
        return _iwxpkdmg.Category.t;
      case _ifkkj8i4.DataImport:
        return _ifkkj8i4.DataImport.t;
      case _ilr4dxr8.DataImportBlob:
        return _ilr4dxr8.DataImportBlob.t;
      case _ivweouxc.DataImportLink:
        return _ivweouxc.DataImportLink.t;
      case _iamyw1yn.Entity:
        return _iamyw1yn.Entity.t;
      case _ifl4yivq.EnvelopeGoal:
        return _ifl4yivq.EnvelopeGoal.t;
      case _ikt21dfw.Envelope:
        return _ikt21dfw.Envelope.t;
      case _i46rvf1t.FxRate:
        return _i46rvf1t.FxRate.t;
      case _i629rbc4.LifeGoal:
        return _i629rbc4.LifeGoal.t;
      case _iq8v6nbp.ImaginedScenario:
        return _iq8v6nbp.ImaginedScenario.t;
      case _ikgmcjq7.Institution:
        return _ikgmcjq7.Institution.t;
      case _iclizrec.InstitutionLocation:
        return _iclizrec.InstitutionLocation.t;
      case _irktx9wy.Contact:
        return _irktx9wy.Contact.t;
      case _ito1mt8v.Invoice:
        return _ito1mt8v.Invoice.t;
      case _icczakah.InvoiceDelivery:
        return _icczakah.InvoiceDelivery.t;
      case _ip0bsqst.InvoiceLine:
        return _ip0bsqst.InvoiceLine.t;
      case _inch4yaj.InvoicePayment:
        return _inch4yaj.InvoicePayment.t;
      case _iuf7ady8.InvoiceProfile:
        return _iuf7ady8.InvoiceProfile.t;
      case _iqqjzj2w.Journal:
        return _iqqjzj2w.Journal.t;
      case _i6l0fo54.JournalLine:
        return _i6l0fo54.JournalLine.t;
      case _ivazbnnp.LedgerAccount:
        return _ivazbnnp.LedgerAccount.t;
      case _i7t4btg4.LedgerPeriodLock:
        return _i7t4btg4.LedgerPeriodLock.t;
      case _it063edt.EntityInvite:
        return _it063edt.EntityInvite.t;
      case _i13bpocy.EntityMember:
        return _i13bpocy.EntityMember.t;
      case _igdgld5u.MonthlyAllocation:
        return _igdgld5u.MonthlyAllocation.t;
      case _is7ha23q.Notice:
        return _is7ha23q.Notice.t;
      case _ignezpci.Payee:
        return _ignezpci.Payee.t;
      case _i1vmvtrm.PlaidConnection:
        return _i1vmvtrm.PlaidConnection.t;
      case _izdveuq1.ProjectDraft:
        return _izdveuq1.ProjectDraft.t;
      case _iihbx3e0.PurchaseDecision:
        return _iihbx3e0.PurchaseDecision.t;
      case _is2plg7u.PurchaseReference:
        return _is2plg7u.PurchaseReference.t;
      case _iwqk2tdt.LifePreference:
        return _iwqk2tdt.LifePreference.t;
      case _ip5o2cwz.DocumentLink:
        return _ip5o2cwz.DocumentLink.t;
      case _it5m4ofp.ReceiptAttachment:
        return _it5m4ofp.ReceiptAttachment.t;
      case _i9is7zb8.RecurringTransaction:
        return _i9is7zb8.RecurringTransaction.t;
      case _i99f9doz.UserSettings:
        return _i99f9doz.UserSettings.t;
      case _i20z9jax.TaxProfileRecord:
        return _i20z9jax.TaxProfileRecord.t;
      case _i6dj6ji0.TransactionRule:
        return _i6dj6ji0.TransactionRule.t;
      case _iqhl4hru.Transaction:
        return _iqhl4hru.Transaction.t;
      case _ipio7ws3.TransactionLine:
        return _ipio7ws3.TransactionLine.t;
      case _ign516jt.Transfer:
        return _ign516jt.Transfer.t;
      case _iw6q2afx.AssetPrice:
        return _iw6q2afx.AssetPrice.t;
      case _ilu5i0rn.Wallet:
        return _ilu5i0rn.Wallet.t;
      case _iqqppnaa.WalletHolding:
        return _iqqppnaa.WalletHolding.t;
      case _i73xhbar.WalletNetworkState:
        return _i73xhbar.WalletNetworkState.t;
      case _iq3dotek.WalletPreviewRateWindow:
        return _iq3dotek.WalletPreviewRateWindow.t;
      case _i6m1jx15.WalletTransaction:
        return _i6m1jx15.WalletTransaction.t;
    }
    return null;
  }

  @override
  List<_isp.TableDefinition> getTargetTableDefinitions() =>
      targetTableDefinitions;

  @override
  String getModuleName() => 'openbudget';

  /// Maps any `Record`s known to this [Protocol] to their JSON representation
  ///
  /// Throws in case the record type is not known.
  ///
  /// This method will return `null` (only) for `null` inputs.
  Map<String, dynamic>? mapRecordToJson(Record? record) {
    if (record == null) {
      return null;
    }
    try {
      return _iais.Protocol().mapRecordToJson(record);
    } catch (_) {}
    try {
      return _iacs.Protocol().mapRecordToJson(record);
    } catch (_) {}
    throw Exception('Unsupported record type ${record.runtimeType}');
  }
}
