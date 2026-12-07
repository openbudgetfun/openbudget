// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class AppLocalizationsEn extends AppLocalizations {
  AppLocalizationsEn([String locale = 'en']) : super(locale);

  @override
  String get accountAddButton => 'Add Account';

  @override
  String get accountAddTitle => 'Add Account';

  @override
  String get accountBalanceLabel => 'Starting Balance';

  @override
  String get accountCloseButton => 'Close Account';

  @override
  String get accountCloseConfirm =>
      'Close this account? It will be moved to Closed Accounts.';

  @override
  String get accountCloseSuccess => 'Account closed';

  @override
  String get accountClosed => 'Closed Accounts';

  @override
  String get accountCreateError =>
      'Could not create account. Please try again.';

  @override
  String get accountCreateSuccess => 'Account created';

  @override
  String get accountDeleteButton => 'Delete Permanently';

  @override
  String get accountDeleteConfirm =>
      'Permanently delete this account? This cannot be undone and all associated transactions will be lost.';

  @override
  String get accountDeleteError =>
      'Could not delete account. Please try again.';

  @override
  String get accountDeleteSuccess => 'Account deleted';

  @override
  String get accountDeleteTitle => 'Delete Account';

  @override
  String get accountBalanceCleared => 'Cleared';

  @override
  String get accountBalanceUncleared => 'Uncleared';

  @override
  String get accountDetailBalance => 'Working Balance';

  @override
  String get accountDetailSearchHint => 'Search transactions...';

  @override
  String get accountFilterAll => 'All';

  @override
  String get accountFilterUncleared => 'Uncleared';

  @override
  String get accountFilterCleared => 'Cleared';

  @override
  String get accountFilterReconciled => 'Reconciled';

  @override
  String get accountEditError => 'Could not update account. Please try again.';

  @override
  String get accountEditSuccess => 'Account updated';

  @override
  String get accountEditTitle => 'Edit Account';

  @override
  String get accountEmptySubtitle => 'Add your first account to track balances';

  @override
  String get accountEmptyTitle => 'No Accounts Yet';

  @override
  String get accountListTitle => 'Accounts';

  @override
  String get accountListNotificationsTitle => 'Notifications';

  @override
  String get accountListNotificationsMessage =>
      'OpenBudget will notify you when you have new transactions or overspending.';

  @override
  String get accountLoadError => 'Could not load accounts';

  @override
  String get accountNameLabel => 'Account Name';

  @override
  String get accountOffBudget => 'Tracking Accounts';

  @override
  String get accountOnBudget => 'Budget Accounts';

  @override
  String get accountOnBudgetHint => 'Include in budget calculations';

  @override
  String get accountOnBudgetLabel => 'On Budget';

  @override
  String get accountReopenButton => 'Reopen Account';

  @override
  String get accountReopenSuccess => 'Account reopened';

  @override
  String get accountRunningBalance => 'Running Balance';

  @override
  String get accountTypeCash => 'Cash';

  @override
  String get accountTypeChecking => 'Checking';

  @override
  String get accountTypeCreditCard => 'Credit Card';

  @override
  String get accountTypeCryptoWallet => 'Solana Wallet';

  @override
  String get accountTypeInvestment => 'Investment';

  @override
  String get accountTypeLabel => 'Account Type';

  @override
  String get accountTypeOther => 'Other';

  @override
  String get accountTypeSavings => 'Savings';

  @override
  String get accountNetWorth => 'Net Worth';

  @override
  String get accountTotalAssets => 'Assets';

  @override
  String get accountTotalLiabilities => 'Liabilities';

  @override
  String ageOfMoneyLabel(int days) {
    String _temp0 = intl.Intl.pluralLogic(
      days,
      locale: localeName,
      other: 'Age of Money: $days days',
      one: 'Age of Money: 1 day',
    );
    return '$_temp0';
  }

  @override
  String amountInvalidFormat(int decimals) {
    return 'Enter a valid amount with at most $decimals decimal places';
  }

  @override
  String get appTitle => 'OpenBudget';

  @override
  String get autoAssignAssigning => 'Assigning...';

  @override
  String get autoAssignButton => 'Auto-Assign';

  @override
  String get autoAssignDistributing => 'Distributing to underfunded envelopes';

  @override
  String autoAssignEnvelopeCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count envelopes',
      one: '1 envelope',
    );
    return '$_temp0';
  }

  @override
  String get autoAssignError => 'Could not auto-assign. Please try again.';

  @override
  String get autoAssignNothingToAssign =>
      'All envelopes with goals are fully funded!';

  @override
  String autoAssignSuccess(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Auto-assigned to $count envelopes',
      one: 'Auto-assigned to 1 envelope',
    );
    return '$_temp0';
  }

  @override
  String get autoAssignTitle => 'Auto-Assign';

  @override
  String get bulkAssignEnvelope => 'Assign Envelope';

  @override
  String get bulkAssignError => 'Could not assign envelope. Please try again.';

  @override
  String bulkAssignSuccess(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions updated',
      one: '1 transaction updated',
    );
    return '$_temp0';
  }

  @override
  String get bulkSelectAll => 'Select All';

  @override
  String get bulkCancelSelection => 'Cancel';

  @override
  String get bulkDeselectAll => 'Deselect All';

  @override
  String get bulkSelectEnvelope => 'Select an envelope to assign';

  @override
  String bulkSelectedCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count selected',
      one: '1 selected',
    );
    return '$_temp0';
  }

  @override
  String bulkDeleteConfirm(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions',
      one: '1 transaction',
    );
    return 'Delete $_temp0? This cannot be undone.';
  }

  @override
  String get bulkDeleteError =>
      'Could not delete transactions. Please try again.';

  @override
  String bulkDeleteSuccess(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions deleted',
      one: '1 transaction deleted',
    );
    return '$_temp0';
  }

  @override
  String get bulkDeleteTitle => 'Delete Transactions';

  @override
  String get bulkFlagError => 'Could not set flags. Please try again.';

  @override
  String bulkFlagSuccess(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions flagged',
      one: '1 transaction flagged',
    );
    return '$_temp0';
  }

  @override
  String get bulkSetFlag => 'Set Flag';

  @override
  String get bulkClearFlag => 'Clear Flag';

  @override
  String get bulkClearError =>
      'Could not update transactions. Please try again.';

  @override
  String bulkClearSuccess(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions cleared',
      one: '1 transaction cleared',
    );
    return '$_temp0';
  }

  @override
  String get bulkMarkCleared => 'Mark Cleared';

  @override
  String get bulkMarkUncleared => 'Mark Uncleared';

  @override
  String get budgetAssignMoney => 'Assign Money';

  @override
  String get budgetAgeOfMoneyEmpty => 'Not enough history yet';

  @override
  String get budgetAddCategory => 'Add Category';

  @override
  String get budgetAddEnvelope => 'Add Envelope';

  @override
  String get budgetCollapseExpand => 'Collapse/Expand';

  @override
  String get budgetInlineEditorDetails => 'Details';

  @override
  String get budgetAddExpense => 'Add Expense';

  @override
  String get budgetAddIncome => 'Add Income';

  @override
  String get budgetSpotlightAddPriorities => 'Add Priorities';

  @override
  String get budgetSpotlightAssigned => 'Assigned';

  @override
  String get budgetSpotlightAssign => 'Assign';

  @override
  String get budgetSpotlightEdit => 'Edit';

  @override
  String get budgetSpotlightReflect => 'Reflect';

  @override
  String get budgetSpotlightSpent => 'Spent';

  @override
  String get budgetSpotlightSummarySuffix => 'Summary';

  @override
  String get budgetSpotlightTopPriorities => 'Top Priorities';

  @override
  String get budgetSpotlightTopPrioritiesHint =>
      'Keep your focus categories front and center for this month.';

  @override
  String get budgetSpotlightTotalTargets => 'Total Targets';

  @override
  String get budgetSpotlightUnderfunded => 'Underfunded';

  @override
  String get budgetOnboardingAddAccountsTitle =>
      'Start working with real numbers';

  @override
  String get budgetOnboardingAddAccountsBody =>
      'Every dollar needs a real account balance. Add your account balances to see what you\'re working with.';

  @override
  String get budgetOnboardingAddAccountsCta => 'Add Accounts';

  @override
  String budgetOnboardingAssignMoneyTitle(String amount) {
    return 'Assign Your $amount';
  }

  @override
  String get budgetOnboardingAssignMoneyBody =>
      'This is money in your OpenBudget accounts. Give it a job before payday.';

  @override
  String get budgetOnboardingAssignMoneyPrompt =>
      'Start by asking yourself what this money needs to do before you get paid again.';

  @override
  String get budgetOnboardingAddAnotherAccount => 'Add Another Account';

  @override
  String get budgetOnboardingFinishTitle => 'Spend with confidence and clarity';

  @override
  String get budgetOnboardingFinishBody =>
      'Intentional spending reduces stress, regret, and second-guessing.';

  @override
  String get budgetOnboardingFinishCta => 'Finish Onboarding';

  @override
  String get budgetAllocationError => 'Could not update allocation';

  @override
  String get budgetAllocationUpdated => 'Allocation updated';

  @override
  String get budgetCategoryCreateError => 'Could not create category';

  @override
  String get budgetCategoryCreated => 'Category created';

  @override
  String get budgetCategoryNameLabel => 'Category Name';

  @override
  String get budgetCategoryTotal => 'Total';

  @override
  String get categoryDetailAmountToAssignThisMonth =>
      'Amount to Assign This Month';

  @override
  String get categoryDetailAssignedSoFar => 'Assigned So Far';

  @override
  String categoryDetailAssignMore(String amount) {
    return 'Assign $amount more to meet your target';
  }

  @override
  String get categoryDetailBalanceTitle => 'Balance';

  @override
  String get categoryDetailDeleteConfirm =>
      'Delete this category and its budget history?';

  @override
  String get categoryDetailDeleteEnvelope => 'Delete Category';

  @override
  String get categoryDetailEditEnvelope => 'Rename Category';

  @override
  String get categoryDetailHideEnvelope => 'Hide Category';

  @override
  String get categoryDetailNotesTitle => 'Notes';

  @override
  String get categoryDetailSnoozeGoal => 'Snooze for this month';

  @override
  String get categoryDetailTargetMet => 'You\'ve met your target!';

  @override
  String get categoryDetailTargetTitle => 'Target';

  @override
  String get categoryDetailToGo => 'To Go';

  @override
  String get categoryDetailUnhideEnvelope => 'Unhide Category';

  @override
  String get budgetColumnAvailable => 'Available';

  @override
  String get budgetColumnBudgeted => 'Budgeted';

  @override
  String get budgetColumnSpent => 'Spent';

  @override
  String get budgetCopyLastMonth => 'Copy Last Month';

  @override
  String get budgetCopyLastMonthConfirm =>
      'Copy all budget allocations from last month to the current month? This will overwrite any existing allocations.';

  @override
  String get budgetCopyLastMonthError =>
      'Could not copy previous month. Please try again.';

  @override
  String get budgetCopyLastMonthSuccess =>
      'Allocations copied from previous month';

  @override
  String get budgetDeleteButton => 'Delete';

  @override
  String budgetDeleteConfirm(String name) {
    return 'Delete \"$name\"? This will permanently remove the budget and all its data.';
  }

  @override
  String get budgetDeleteError => 'Could not delete budget. Please try again.';

  @override
  String get budgetDeleteSuccess => 'Budget deleted';

  @override
  String get budgetDeleteTitle => 'Delete Budget';

  @override
  String get budgetEditCategoryError =>
      'Could not rename category. Please try again.';

  @override
  String get budgetEditCategorySuccess => 'Category renamed';

  @override
  String get budgetEditCategoryTitle => 'Rename Category';

  @override
  String get budgetEmptySubtitle =>
      'Add your first envelope category to start budgeting';

  @override
  String get budgetEmptyTitle => 'No Categories Yet';

  @override
  String get budgetEnvelopeAmountLabel => 'Budgeted Amount';

  @override
  String get budgetEnvelopeCreateError => 'Could not create envelope';

  @override
  String get budgetEnvelopeCreated => 'Envelope created';

  @override
  String get budgetEnvelopeNameLabel => 'Envelope Name';

  @override
  String budgetHiddenCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count hidden',
      one: '1 hidden',
    );
    return '$_temp0';
  }

  @override
  String get budgetGoToToday => 'Back to Today';

  @override
  String get budgetMonthPickerTitle => 'Jump to Month';

  @override
  String get budgetHideCategory => 'Hide Category';

  @override
  String get budgetHideEnvelope => 'Hide Envelope';

  @override
  String get budgetHiddenLabel => 'Hidden';

  @override
  String get budgetLoadError => 'Could not load budget details';

  @override
  String get budgetMonthApril => 'April';

  @override
  String get budgetMonthAugust => 'August';

  @override
  String get budgetMonthDecember => 'December';

  @override
  String get budgetMonthFebruary => 'February';

  @override
  String get budgetMonthJanuary => 'January';

  @override
  String get budgetMonthJuly => 'July';

  @override
  String get budgetMonthJune => 'June';

  @override
  String get budgetMonthMarch => 'March';

  @override
  String get budgetMonthMay => 'May';

  @override
  String get budgetMonthNovember => 'November';

  @override
  String get budgetMonthOctober => 'October';

  @override
  String get budgetMonthSeptember => 'September';

  @override
  String budgetOverspentWarning(String amount) {
    return 'Overspent: $amount';
  }

  @override
  String get budgetReadyToAssign => 'Ready to Assign';

  @override
  String get budgetTotalIncome => 'Income';

  @override
  String get budgetTotalBudgeted => 'Budgeted';

  @override
  String get budgetTotalActivity => 'Activity';

  @override
  String get budgetReorderCategories => 'Reorder Categories';

  @override
  String get budgetReorderDone => 'Done';

  @override
  String get budgetReorderError => 'Could not reorder categories';

  @override
  String get budgetReorderHint => 'Drag to reorder categories';

  @override
  String get budgetReorderSuccess => 'Categories reordered';

  @override
  String get budgetShowHidden => 'Show Hidden';

  @override
  String get budgetSearchHint => 'Search envelopes...';

  @override
  String get budgetSearchNoResults => 'No matching envelopes';

  @override
  String budgetSearchResultCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count matches',
      one: '1 match',
    );
    return '$_temp0';
  }

  @override
  String get budgetUnhideCategory => 'Unhide Category';

  @override
  String get budgetUnhideEnvelope => 'Unhide Envelope';

  @override
  String get budgetViewAccounts => 'Accounts';

  @override
  String get categoryTrendsEmptySubtitle =>
      'Add categorized transactions to see spending trends by category';

  @override
  String get categoryTrendsEmptyTitle => 'No Category Data';

  @override
  String get categoryTrendsLoadError => 'Could not load category trends';

  @override
  String get categoryTrendsTitle => 'Category Trends';

  @override
  String get comparisonTitle => 'Budget Comparison';

  @override
  String get comparisonMonthRange => 'Month Range';

  @override
  String comparisonMonths(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Last $count months',
      one: 'Last 1 month',
    );
    return '$_temp0';
  }

  @override
  String get comparisonLoadError => 'Could not load comparison data';

  @override
  String get comparisonEmptyTitle => 'No Budget Data';

  @override
  String get comparisonEmptySubtitle =>
      'Add categories and envelopes to compare months';

  @override
  String get comparisonCategoryLabel => 'Category';

  @override
  String get comparisonTotalLabel => 'Total Spending';

  @override
  String get createBudgetButton => 'Create';

  @override
  String get createBudgetCreating => 'Creating...';

  @override
  String get createBudgetCurrencyLabel => 'Primary Currency';

  @override
  String get createBudgetError => 'Could not create budget. Please try again.';

  @override
  String get createBudgetNameLabel => 'Budget Name';

  @override
  String get createBudgetSuccess => 'Budget created successfully';

  @override
  String get createBudgetTitle => 'Create Budget';

  @override
  String get createBudgetDefaultName => 'My Plan';

  @override
  String get createBudgetPersonalize => 'Personalize Your Plan';

  @override
  String get createBudgetPlanCurrency => 'Plan Currency';

  @override
  String get createBudgetWelcomeTitle => 'Welcome, new OpenBudgeter!';

  @override
  String get createBudgetWelcomeSubtitle =>
      'We\'ll show you how to give every dollar a job so you can spend without second-guessing.';

  @override
  String get createBudgetWelcomeBody =>
      'First, let\'s make sure your categories are in tip-top shape.';

  @override
  String get creditCardPaymentsTitle => 'Credit Card Payments';

  @override
  String get creditCardSpentThisMonth => 'Spent this month';

  @override
  String get deleteConfirmButton => 'Delete';

  @override
  String get deleteConfirmMessage => 'Are you sure you want to delete this?';

  @override
  String get deleteConfirmTitle => 'Delete';

  @override
  String get deleteError => 'Could not delete. Please try again.';

  @override
  String get deleteSuccess => 'Deleted successfully';

  @override
  String get dialogCancel => 'Cancel';

  @override
  String get dialogDone => 'Done';

  @override
  String get dialogSave => 'Save';

  @override
  String get dialogSaving => 'Saving...';

  @override
  String duplicateWarning(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Possible duplicates: $count similar transactions found',
      one: 'Possible duplicate: 1 similar transaction found',
    );
    return '$_temp0';
  }

  @override
  String get editEnvelopeError => 'Could not update envelope';

  @override
  String get editEnvelopeSaved => 'Envelope updated';

  @override
  String get editEnvelopeTitle => 'Edit Envelope';

  @override
  String get envelopeActionEditEnvelope => 'Edit Envelope';

  @override
  String get envelopeActionMoveMoney => 'Move Money';

  @override
  String get envelopeActionSetGoal => 'Set Goal';

  @override
  String get envelopeActivityTitle => 'Activity';

  @override
  String get envelopeAssigned => 'Assigned';

  @override
  String get envelopeAvailable => 'Available';

  @override
  String envelopeCarryover(String amount) {
    return 'Carried over: $amount';
  }

  @override
  String get envelopeFromLastMonth => 'From Last Month';

  @override
  String get envelopeNoActivity => 'No transactions this month';

  @override
  String get envelopeNoteHint => 'Add a note for this envelope (optional)';

  @override
  String get envelopeNoteLabel => 'Note';

  @override
  String get envelopeReorderHint =>
      'Long press an envelope to reorder within category';

  @override
  String envelopeUnderfunded(String amount) {
    return '$amount needed';
  }

  @override
  String get goalAmountLabel => 'Target Amount';

  @override
  String get goalDateLabel => 'Target Date';

  @override
  String get goalDateSelect => 'Select a date';

  @override
  String get goalError => 'Could not save goal. Please try again.';

  @override
  String get goalRemove => 'Remove Goal';

  @override
  String get goalRemoved => 'Goal removed';

  @override
  String get goalSaved => 'Goal saved';

  @override
  String get goalSetGoal => 'Set Goal';

  @override
  String get goalSetTitle => 'Set Goal';

  @override
  String get goalTypeBalance => 'Balance';

  @override
  String get goalTypeByDate => 'By Date';

  @override
  String get goalTypeLabel => 'Goal Type';

  @override
  String get goalTypeMonthly => 'Monthly';

  @override
  String homeBudgetAccounts(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count accounts',
      one: '1 account',
    );
    return '$_temp0';
  }

  @override
  String homeBudgetCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count budgets',
      one: '1 budget',
    );
    return '$_temp0';
  }

  @override
  String homeBudgetOverspent(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count overspent',
      one: '1 overspent',
    );
    return '$_temp0';
  }

  @override
  String homeBudgetReadyToAssign(String amount) {
    return '$amount to assign';
  }

  @override
  String get homeBudgetTotalBalance => 'Total Balance';

  @override
  String get homeCreateBudget => 'Create Your First Budget';

  @override
  String get homeLoadError => 'Could not load budgets';

  @override
  String get homeLogout => 'Sign Out';

  @override
  String get homeNetWorthLabel => 'Net Worth';

  @override
  String homeNetWorthAccounts(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count accounts',
      one: '1 account',
    );
    return '$_temp0';
  }

  @override
  String get homeNoBudgets => 'No Budgets Yet';

  @override
  String get homeRetry => 'Retry';

  @override
  String importButton(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Import $count Transactions',
      one: 'Import 1 Transaction',
    );
    return '$_temp0';
  }

  @override
  String get importCsvHint =>
      'Date,Description,Amount\n2026-01-15,Grocery Store,-45.50\n2026-01-16,Paycheck,2500.00';

  @override
  String get importCsvLabel => 'CSV Data';

  @override
  String get importError => 'Could not import transactions. Please try again.';

  @override
  String get importImporting => 'Importing...';

  @override
  String get importInstructions =>
      'Paste CSV data with columns for date, description, and amount. Headers are auto-detected.';

  @override
  String importMoreRows(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '...and $count more rows',
      one: '...and 1 more row',
    );
    return '$_temp0';
  }

  @override
  String get importPreview => 'Preview';

  @override
  String importPreviewCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions to import',
      one: '1 transaction to import',
    );
    return '$_temp0';
  }

  @override
  String importSuccess(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions imported',
      one: '1 transaction imported',
    );
    return '$_temp0';
  }

  @override
  String get importTitle => 'Import Transactions';

  @override
  String get loginButton => 'Log In';

  @override
  String get loginContinueWithApple => 'Continue with Apple';

  @override
  String get loginContinueWithGoogle => 'Continue with Google';

  @override
  String get loginCreateAccount => 'Create Account';

  @override
  String get loginEmailLabel => 'Email';

  @override
  String get loginForgotPassword => 'Forgot Password?';

  @override
  String get loginLoading => 'Signing In...';

  @override
  String get loginOrSeparator => 'or';

  @override
  String get loginPasswordLabel => 'Password';

  @override
  String loginProviderUnavailable(String provider) {
    return '$provider is not available yet.';
  }

  @override
  String get loginTitle => 'Welcome to OpenBudget';

  @override
  String get moveMoneyButton => 'Move';

  @override
  String get moveMoneyError => 'Could not move money. Please try again.';

  @override
  String get moveMoneyFrom => 'From Envelope';

  @override
  String get moveMoneySameError => 'Cannot move money to the same envelope';

  @override
  String get moveMoneySuccess => 'Money moved between envelopes';

  @override
  String get moveMoneyTitle => 'Move Money';

  @override
  String get moveMoneyTo => 'To Envelope';

  @override
  String get netWorthAssets => 'Assets';

  @override
  String get netWorthEmptySubtitle =>
      'Add accounts to see your net worth breakdown';

  @override
  String get netWorthEmptyTitle => 'No Accounts Yet';

  @override
  String get netWorthLiabilities => 'Liabilities';

  @override
  String get netWorthLoadError => 'Could not load net worth data';

  @override
  String get netWorthTitle => 'Net Worth';

  @override
  String get payeeAddButton => 'Add Payee';

  @override
  String get payeeAutoEnvelopeHint =>
      'Envelope auto-suggested from last transaction with this payee';

  @override
  String get payeeCreateError => 'Could not create payee. Please try again.';

  @override
  String get payeeCreateSuccess => 'Payee created';

  @override
  String get payeeEditError => 'Could not update payee. Please try again.';

  @override
  String get payeeEditSuccess => 'Payee updated';

  @override
  String get payeeEditTitle => 'Edit Payee';

  @override
  String get payeeEmptySubtitle => 'Add payees to track who you transact with';

  @override
  String get payeeEmptyTitle => 'No Payees Yet';

  @override
  String get payeeLabel => 'Payee';

  @override
  String get payeeListTitle => 'Payees';

  @override
  String get payeeLoadError => 'Could not load payees';

  @override
  String get payeeMergeButton => 'Merge';

  @override
  String get payeeMergeError => 'Could not merge payees. Please try again.';

  @override
  String get payeeMergeInto => 'Merge into';

  @override
  String get payeeMergeSuccess => 'Payees merged';

  @override
  String get payeeMergeTitle => 'Merge Payee';

  @override
  String get payeeNameLabel => 'Payee Name';

  @override
  String get payeeNone => 'No Payee';

  @override
  String get payeeSearchHint => 'Search payees...';

  @override
  String get payeeSearchNoResults => 'No matching payees';

  @override
  String payeeSearchResultCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count payees',
      one: '1 payee',
    );
    return '$_temp0';
  }

  @override
  String get quickBudgetAverageBudgeted => 'Average Budgeted';

  @override
  String get quickBudgetAverageSpent => 'Average Spent';

  @override
  String get quickBudgetError => 'Could not load budget suggestions';

  @override
  String get quickBudgetLastMonth => 'Budgeted Last Month';

  @override
  String get quickBudgetSpentLastMonth => 'Spent Last Month';

  @override
  String get quickBudgetTitle => 'Quick Budget';

  @override
  String get reconcileAdjustmentNote =>
      'An adjustment transaction will be created for the difference.';

  @override
  String get reconcileBalanceHint => 'Enter your current bank balance';

  @override
  String get reconcileBalanceLabel => 'Statement Balance';

  @override
  String get reconcileButton => 'Reconcile';

  @override
  String get reconcileClearedBalance => 'Cleared Balance';

  @override
  String get reconcileDifference => 'Difference';

  @override
  String get reconcileError => 'Could not reconcile account. Please try again.';

  @override
  String get reconcileMessage =>
      'Mark all cleared transactions as reconciled? This locks them from further editing.';

  @override
  String get recentMovesArrowLabel => 'to';

  @override
  String get recentMovesDetailTitle => 'Moves';

  @override
  String get recentMovesEmptySubtitle =>
      'Moves and assignments will appear here as you budget.';

  @override
  String get recentMovesEmptyTitle => 'No recent moves yet';

  @override
  String recentMovesNoEnvelopeHistory(String envelopeName) {
    return 'No move history for $envelopeName';
  }

  @override
  String get recentMovesNoEnvelopeHistoryHint =>
      'This envelope has not been part of a recorded move yet.';

  @override
  String get recentMovesReadyToAssign => 'Ready to Assign';

  @override
  String get recentMovesTabAll => 'All';

  @override
  String get recentMovesTabAssigned => 'Assigned';

  @override
  String get recentMovesTabMoved => 'Moved';

  @override
  String get recentMovesTitle => 'Recent Moves';

  @override
  String get recentMovesCoachTitle => 'Recent Moves';

  @override
  String get recentMovesCoachBody =>
      'OpenBudget keeps a 34-day history of assignments and money moves for each plan.';

  @override
  String get recentMovesCoachHint =>
      'Tap any blue category chip to view move details for that category.';

  @override
  String get recentMovesCoachGotIt => 'Got It!';

  @override
  String get recentMovesUnnamedEnvelope => 'Unnamed Envelope';

  @override
  String reconcileSuccess(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions reconciled',
      one: '1 transaction reconciled',
      zero: 'No transactions to reconcile',
    );
    return '$_temp0';
  }

  @override
  String reconcileSuccessWithAdjustment(int count, String adjustment) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions reconciled with $adjustment adjustment',
      one: '1 transaction reconciled with $adjustment adjustment',
      zero: 'Reconciled with $adjustment adjustment',
    );
    return '$_temp0';
  }

  @override
  String get reconcileTitle => 'Reconcile Account';

  @override
  String get recurringAddButton => 'Add Recurring';

  @override
  String get recurringAddTitle => 'Add Recurring Transaction';

  @override
  String recurringAutoPosted(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count scheduled transactions auto-posted',
      one: '1 scheduled transaction auto-posted',
    );
    return '$_temp0';
  }

  @override
  String get recurringCreateError =>
      'Could not create recurring transaction. Please try again.';

  @override
  String get recurringCreateSuccess => 'Recurring transaction created';

  @override
  String recurringDueBanner(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count scheduled transactions are due',
      one: '1 scheduled transaction is due',
    );
    return '$_temp0';
  }

  @override
  String get recurringDueLabel => 'Due now';

  @override
  String get recurringEditError =>
      'Could not update recurring transaction. Please try again.';

  @override
  String get recurringEditSuccess => 'Recurring transaction updated';

  @override
  String get recurringEditTitle => 'Edit Recurring Transaction';

  @override
  String get recurringEmptySubtitle =>
      'Set up recurring transactions for bills, subscriptions, and regular income';

  @override
  String get recurringEmptyTitle => 'No Recurring Transactions';

  @override
  String get recurringFreqBiweekly => 'Biweekly';

  @override
  String get recurringFreqDaily => 'Daily';

  @override
  String get recurringFreqMonthly => 'Monthly';

  @override
  String get recurringFreqWeekly => 'Weekly';

  @override
  String get recurringFreqYearly => 'Yearly';

  @override
  String get recurringFrequencyLabel => 'Frequency';

  @override
  String get recurringListTitle => 'Recurring Transactions';

  @override
  String get recurringLoadError => 'Could not load recurring transactions';

  @override
  String get recurringNextDate => 'Next';

  @override
  String get recurringPostDue => 'Post Now';

  @override
  String get recurringPostError =>
      'Could not post scheduled transactions. Please try again.';

  @override
  String recurringPostSuccess(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions posted',
      one: '1 transaction posted',
    );
    return '$_temp0';
  }

  @override
  String recurringTotalCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count recurring transactions',
      one: '1 recurring transaction',
    );
    return '$_temp0';
  }

  @override
  String get recurringPosting => 'Posting...';

  @override
  String get recurringSkipButton => 'Skip';

  @override
  String get recurringSkipError =>
      'Could not skip occurrence. Please try again.';

  @override
  String get recurringSkipSuccess => 'Occurrence skipped';

  @override
  String get recurringStartDate => 'Start Date';

  @override
  String get scheduledCalendarTitle => 'Schedule Calendar';

  @override
  String get scheduledCalendarLoadError => 'Could not load calendar data';

  @override
  String get scheduledCalendarNoEvents =>
      'No scheduled transactions on this day';

  @override
  String get scheduledCalendarSelectDay =>
      'Tap a day to see scheduled transactions';

  @override
  String get scheduledCalendarMon => 'Mon';

  @override
  String get scheduledCalendarTue => 'Tue';

  @override
  String get scheduledCalendarWed => 'Wed';

  @override
  String get scheduledCalendarThu => 'Thu';

  @override
  String get scheduledCalendarFri => 'Fri';

  @override
  String get scheduledCalendarSat => 'Sat';

  @override
  String get scheduledCalendarSun => 'Sun';

  @override
  String get registerAlreadyHaveAccount => 'Already have an account? Sign In';

  @override
  String get registerCodeError =>
      'Invalid verification code. Please try again.';

  @override
  String get registerCodeLabel => 'Verification Code';

  @override
  String get registerCodeRequired => 'Please enter the verification code';

  @override
  String get registerConfirmPassword => 'Confirm Password';

  @override
  String get registerCreateAccount => 'Create Account';

  @override
  String get registerEmailError =>
      'Could not start registration. Please try again.';

  @override
  String get registerEmailRequired => 'Please enter your email address';

  @override
  String get registerPasswordMismatch => 'Passwords do not match';

  @override
  String get registerPasswordRequired => 'Please enter a password';

  @override
  String get registerSendCode => 'Send Verification Code';

  @override
  String get registerStepCode =>
      'Enter the verification code sent to your email';

  @override
  String get registerStepEmail => 'Enter your email to get started';

  @override
  String get registerStepPassword => 'Choose a password for your account';

  @override
  String get registerSubmitting => 'Please wait...';

  @override
  String get registerTitle => 'Create Account';

  @override
  String get registerVerifyCode => 'Verify Code';

  @override
  String get reportsEmptySubtitle =>
      'Add transactions to see spending reports for this month';

  @override
  String get reportsEmptyTitle => 'No Data Yet';

  @override
  String get reportsExpenses => 'Expenses';

  @override
  String get reportsIncome => 'Income';

  @override
  String get reportsLoadError => 'Could not load report data';

  @override
  String get reportsNetIncome => 'Net Income';

  @override
  String get reportsSpendingByCategory => 'Spending by Category';

  @override
  String get reportsUncategorised => 'Uncategorized';

  @override
  String get reportsTitle => 'Reports';

  @override
  String get reportsTransactions => 'Transactions';

  @override
  String get settingsAccountSection => 'Account';

  @override
  String get settingsAccountEmail => 'openbudget.user@email.com';

  @override
  String get settingsAccountSettings => 'Account Settings';

  @override
  String get settingsAccountSettingsHint =>
      'Update login credentials or account security';

  @override
  String get settingsAppIcon => 'App Icon';

  @override
  String get settingsAppIconHint =>
      'Applies instantly to OpenBudget in-app branding previews.';

  @override
  String get settingsAppIconInk => 'Ink';

  @override
  String get settingsAppIconNight => 'Night';

  @override
  String get settingsAppIconPrimary => 'Paper';

  @override
  String get settingsAppSection => 'App';

  @override
  String get settingsBalanceStyle => 'Balance Style';

  @override
  String get settingsBalanceStyleAccessible => 'Differentiate Without Color';

  @override
  String get settingsBalanceStyleDefault => 'Default';

  @override
  String get settingsBudgetName => 'Budget Name';

  @override
  String get settingsBudgetSection => 'Budget';

  @override
  String get settingsCaliforniaPrivacyPolicy => 'California Privacy Policy';

  @override
  String get settingsCurrencyPlacement => 'Currency Placement';

  @override
  String get settingsCurrencyPlacementAfter => 'After Amount (123,456.78\$)';

  @override
  String get settingsCurrencyPlacementBefore => 'Before Amount (\$123,456.78)';

  @override
  String get settingsCurrencyUpdateError =>
      'Could not update plan currency. Please try again.';

  @override
  String settingsCurrencyUpdated(String currencyCode) {
    return 'Plan currency updated to $currencyCode';
  }

  @override
  String get settingsCurrency => 'Currency';

  @override
  String get settingsDataSection => 'Data';

  @override
  String get settingsCurrentPlan => 'Current Plan';

  @override
  String get settingsDateFormat => 'Date Format';

  @override
  String get settingsDateFormatDayMonthYear => '30/12/2025';

  @override
  String get settingsDateFormatMonthDayYear => '12/30/2025';

  @override
  String get settingsDateFormatYearMonthDay => '2025-12-30';

  @override
  String get settingsDeletePlan => 'Delete Plan';

  @override
  String get settingsDisplayOptions => 'Display Options';

  @override
  String get settingsDisplayOptionsHint =>
      'Display options are applied instantly across OpenBudget screens.';

  @override
  String get settingsDisplayCurrency => 'Display Currency';

  @override
  String get settingsDisplayCurrencyMatchDefault =>
      'Match Plan Currency (Default)';

  @override
  String get settingsDisplayCurrencyUpdateError =>
      'Could not update display currency. Please try again.';

  @override
  String settingsDisplayCurrencyUpdated(String currencyCode) {
    return 'Display currency updated to $currencyCode';
  }

  @override
  String get settingsDisplayCurrencyDefaultUpdated =>
      'Display currency now matches plan currency.';

  @override
  String get settingsExportData => 'Export Budget';

  @override
  String get settingsExportDataHint =>
      'Copy all budget data as JSON to clipboard';

  @override
  String get settingsExportError =>
      'Could not export budget data. Please try again.';

  @override
  String get settingsExportSuccess => 'Budget data copied to clipboard';

  @override
  String get settingsFreshStartButton => 'Create New Plan';

  @override
  String get settingsFreshStartHint =>
      'Create a new plan from scratch while keeping your existing plan intact.';

  @override
  String get settingsFreshStart => 'Make a Fresh Start';

  @override
  String get settingsLastSynced => 'App last synced: 2026-02-21T02:00:00Z';

  @override
  String get settingsLegal => 'Legal';

  @override
  String get settingsLoadError => 'Could not load settings';

  @override
  String get settingsLoggedInAs => 'Logged in as';

  @override
  String get settingsLogOut => 'Log Out';

  @override
  String get settingsLogoutConfirm => 'Are you sure you want to sign out?';

  @override
  String get settingsManageBankConnections => 'Manage Bank Connections';

  @override
  String get settingsMiscSection => 'Misc';

  @override
  String get settingsNavigationSection => 'Quick Access';

  @override
  String get settingsNewPlan => 'New Plan';

  @override
  String get settingsNumberFormat => 'Number Format';

  @override
  String get settingsNumberFormatEuropean => '123.456,78';

  @override
  String get settingsNumberFormatStandard => '123,456.78';

  @override
  String get settingsOpenPlan => 'Open Plan';

  @override
  String get settingsPlanSettings => 'Plan Settings';

  @override
  String get settingsPrivacySection => 'Privacy';

  @override
  String get settingsHideAmounts => 'Hide Amounts';

  @override
  String get settingsHideAmountsHint =>
      'Conceal balances and transaction amounts.';

  @override
  String get settingsHideProgressBars => 'Hide Progress Bars';

  @override
  String get settingsHideProgressBarsHint =>
      'Hide spending and funding progress visuals.';

  @override
  String get settingsRenameBudget => 'Rename Budget';

  @override
  String get settingsRenameError =>
      'Could not rename budget. Please try again.';

  @override
  String get settingsRenameSuccess => 'Budget renamed';

  @override
  String get settingsPrivacyPolicy => 'Privacy Policy';

  @override
  String get settingsTermsOfService => 'Terms of Service';

  @override
  String get settingsTogether => 'OpenBudget Together';

  @override
  String get settingsTitle => 'Settings';

  @override
  String settingsVersion(String version) {
    return 'App Version $version';
  }

  @override
  String get settingsYourPrivacyChoices => 'Your Privacy Choices';

  @override
  String get spendingByPayeeBreakdown => 'Spending Breakdown';

  @override
  String get spendingByPayeeEmptySubtitle =>
      'Add expense transactions to see spending by payee';

  @override
  String get spendingByPayeeEmptyTitle => 'No Payee Data';

  @override
  String get spendingByPayeePayeeCount => 'Payees';

  @override
  String get spendingByPayeeTitle => 'Spending by Payee';

  @override
  String get spendingByPayeeTotalSpent => 'Total Spent';

  @override
  String spendingByPayeeTransactionCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions',
      one: '1 transaction',
    );
    return '$_temp0';
  }

  @override
  String get spendingTrendsAvgExpenses => 'Avg. Expenses';

  @override
  String get spendingTrendsAvgIncome => 'Avg. Income';

  @override
  String get spendingTrendsBreakdown => 'Monthly Breakdown';

  @override
  String get spendingTrendsEmptySubtitle =>
      'Add transactions to see spending trends over time';

  @override
  String get spendingTrendsEmptyTitle => 'No Spending Data';

  @override
  String get spendingTrendsLoadError => 'Could not load spending trends';

  @override
  String get spendingTrendsMonthly => 'Monthly Comparison';

  @override
  String get spendingTrendsTitle => 'Spending Trends';

  @override
  String get splitAddSplit => 'Add Split';

  @override
  String get splitAmountLabel => 'Amount';

  @override
  String splitCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count splits',
      one: '1 split',
    );
    return '$_temp0';
  }

  @override
  String get splitEnvelopeLabel => 'Envelope';

  @override
  String get splitLabel => 'Split';

  @override
  String get splitMemoLabel => 'Memo (optional)';

  @override
  String get splitMinimumError => 'At least two splits are required';

  @override
  String get splitMismatchError => 'Split amounts must equal the total';

  @override
  String get splitRemainingLabel => 'Remaining to assign';

  @override
  String get splitRemoveSplit => 'Remove';

  @override
  String get splitSaveError =>
      'Could not save split transaction. Please try again.';

  @override
  String get splitSaveSuccess => 'Split transaction saved';

  @override
  String get splitTransactionTitle => 'Split Transaction';

  @override
  String get templateApplyButton => 'Apply';

  @override
  String get templateApplyError =>
      'Could not apply template. Please try again.';

  @override
  String get templateApplySuccess => 'Template applied to current month';

  @override
  String get templateDeleteError =>
      'Could not delete template. Please try again.';

  @override
  String get templateDeleteSuccess => 'Template deleted';

  @override
  String get templateEmptySubtitle =>
      'Save your current month allocations as a template to quickly set up future months.';

  @override
  String get templateEmptyTitle => 'No Templates';

  @override
  String get templateNameHint => 'e.g. Standard Month';

  @override
  String get templateNameLabel => 'Template Name';

  @override
  String get templateSaveButton => 'Save Current Month as Template';

  @override
  String get templateSaveError => 'Could not save template. Please try again.';

  @override
  String get templateSaveSuccess => 'Template saved';

  @override
  String get templateTitle => 'Budget Templates';

  @override
  String get themeDark => 'Dark';

  @override
  String get themeLight => 'Light';

  @override
  String get themeSystem => 'System';

  @override
  String get themeTitle => 'Appearance';

  @override
  String get transactionAddExpense => 'Add Expense';

  @override
  String get transactionFlagTitle => 'Set Flag';

  @override
  String get transactionFlagRed => 'Red';

  @override
  String get transactionFlagOrange => 'Orange';

  @override
  String get transactionFlagYellow => 'Yellow';

  @override
  String get transactionFlagGreen => 'Green';

  @override
  String get transactionFlagBlue => 'Blue';

  @override
  String get transactionFlagPurple => 'Purple';

  @override
  String get transactionFlagClear => 'Clear Flag';

  @override
  String get transactionAddIncome => 'Add Income';

  @override
  String get transactionAmountLabel => 'Amount';

  @override
  String get transactionCleared => 'Cleared';

  @override
  String get transactionDateToday => 'Today';

  @override
  String get transactionDateYesterday => 'Yesterday';

  @override
  String get transactionDescriptionLabel => 'Description';

  @override
  String get transactionEditError =>
      'Could not update transaction. Please try again.';

  @override
  String get transactionEditSuccess => 'Transaction updated';

  @override
  String get transactionEditTitle => 'Edit Transaction';

  @override
  String get transactionEmpty => 'No transactions yet';

  @override
  String get transactionError =>
      'Could not save transaction. Please try again.';

  @override
  String get transactionExportCsv => 'Copy as CSV';

  @override
  String transactionExportSuccess(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count transactions copied to clipboard',
      one: '1 transaction copied to clipboard',
    );
    return '$_temp0';
  }

  @override
  String get transactionFilterAll => 'All';

  @override
  String get transactionFilterCleared => 'Cleared';

  @override
  String get transactionFilterExpense => 'Expense';

  @override
  String get transactionFilterFlagged => 'Flagged';

  @override
  String get transactionFilterIncome => 'Income';

  @override
  String get transactionFilterReconciled => 'Reconciled';

  @override
  String get transactionFilterStatus => 'Status';

  @override
  String get transactionFilterUncleared => 'Uncleared';

  @override
  String get transactionListTitle => 'Transactions';

  @override
  String get transactionLoadError => 'Could not load transactions';

  @override
  String get transactionMemoHint => 'Add a note (optional)';

  @override
  String get transactionMemoLabel => 'Memo';

  @override
  String get transactionNoResults => 'No matching transactions';

  @override
  String get transactionReconciled => 'Reconciled';

  @override
  String transactionResultCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count results',
      one: '1 result',
    );
    return '$_temp0';
  }

  @override
  String get transactionSave => 'Save Transaction';

  @override
  String get transactionDateRangeFilter => 'Date range';

  @override
  String get transactionDateRangeClear => 'Clear date filter';

  @override
  String get transactionSearchHint => 'Search description or memo...';

  @override
  String get transactionSubmitting => 'Saving...';

  @override
  String get transactionSuccess => 'Transaction saved';

  @override
  String get transactionUnassigned => 'Unassigned';

  @override
  String get transactionUncleared => 'Uncleared';

  @override
  String get transferButton => 'Transfer';

  @override
  String get transferDate => 'Transfer Date';

  @override
  String get transferDefaultDescription => 'Account Transfer';

  @override
  String get transferError => 'Could not complete transfer. Please try again.';

  @override
  String get transferFromAccount => 'From Account';

  @override
  String get transferNeedTwoAccounts =>
      'You need at least two accounts to make a transfer';

  @override
  String get transferSameAccountError => 'Cannot transfer to the same account';

  @override
  String get transferSuccess => 'Transfer saved';

  @override
  String get transferTitle => 'Transfer';

  @override
  String get transactionRulesTitle => 'Transaction Rules';

  @override
  String get transactionRulesEmptyTitle => 'No Rules Yet';

  @override
  String get transactionRulesEmptySubtitle =>
      'Create rules to auto-assign envelopes when you select a payee';

  @override
  String get transactionRulesLoadError => 'Could not load transaction rules';

  @override
  String get transactionRulesAddButton => 'Add Rule';

  @override
  String get transactionRulesPayeeLabel => 'When payee is';

  @override
  String get transactionRulesEnvelopeLabel => 'Assign to envelope';

  @override
  String get transactionRulesCreateError =>
      'Could not create rule. Please try again.';

  @override
  String get transactionRulesCreateSuccess => 'Rule created';

  @override
  String get transactionRulesDeleteError =>
      'Could not delete rule. Please try again.';

  @override
  String get transactionRulesDeleteSuccess => 'Rule deleted';

  @override
  String get transactionRulesToggleError =>
      'Could not update rule. Please try again.';

  @override
  String get transactionRulesEnabled => 'Enabled';

  @override
  String get transactionRulesDisabled => 'Disabled';

  @override
  String transactionRulesTotalCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count total',
      one: '1 total',
    );
    return '$_temp0';
  }

  @override
  String get transactionRulesAutoAssigned => 'Auto-assigned by rule';

  @override
  String get transferToAccount => 'To Account';

  @override
  String get undoAction => 'Undo';

  @override
  String get undoDeleteSuccess => 'Restored successfully';

  @override
  String get undoDeleteError => 'Could not restore. Please try again.';

  @override
  String get transactionSortTitle => 'Sort by';

  @override
  String get transactionSortDateDesc => 'Date (newest first)';

  @override
  String get transactionSortDateAsc => 'Date (oldest first)';

  @override
  String get transactionSortAmountDesc => 'Amount (highest first)';

  @override
  String get transactionSortAmountAsc => 'Amount (lowest first)';

  @override
  String get transactionSortDescription => 'Description (A-Z)';

  @override
  String get tabPlan => 'Plan';

  @override
  String get tabAccounts => 'Accounts';

  @override
  String get tabAdd => 'Add';

  @override
  String get tabReflect => 'Reflect';

  @override
  String get tabMore => 'More';

  @override
  String get addTransactionSheetTitle => 'Add Transaction';

  @override
  String get addTransactionIncome => 'Add Income';

  @override
  String get addTransactionExpense => 'Add Expense';

  @override
  String get addTransactionTransfer => 'Transfer';

  @override
  String get moreScreenTitle => 'More';

  @override
  String get moreRecurring => 'Recurring Transactions';

  @override
  String get morePayees => 'Payees';

  @override
  String get moreRules => 'Transaction Rules';

  @override
  String get moreImport => 'Import Transactions';

  @override
  String get moreSettings => 'Settings';

  @override
  String get accountSettingsUnavailableHint =>
      'Currently unavailable in this build.';

  @override
  String get accountSettingsReadOnlyNotice =>
      'Account settings are read-only in this build. Profile, login method, and security updates are unavailable.';

  @override
  String get accountSettingsProfile => 'Profile';

  @override
  String get accountSettingsFirstName => 'First Name';

  @override
  String get accountSettingsUnavailableFieldHint => 'Unavailable in this build';

  @override
  String get accountSettingsSaveUnavailable => 'Save (Unavailable)';

  @override
  String get accountSettingsLoginMethods => 'Login Methods';

  @override
  String get accountSettingsEmailPassword => 'Email & Password';

  @override
  String get accountSettingsChangeEmailPassword => 'Change Email & Password';

  @override
  String get accountSettingsSocialLoginUnavailable =>
      'Apple and Google login method changes are unavailable in this build.';

  @override
  String get accountSettingsTwoStepVerification => 'Two-Step Verification';

  @override
  String get accountSettingsTwoStepHint =>
      'Increase your OpenBudget login security by adding a second method of login.';

  @override
  String get accountSettingsSetUp => 'Set Up';

  @override
  String get accountSettingsDeleteSectionHint =>
      'Permanently delete your OpenBudget account and everything in it.';

  @override
  String get accountSettingsDeleteHint =>
      'You will be asked to confirm on the next page.';

  @override
  String get settingsAccountsOverviewHint =>
      'View and organize every account in your budget.';

  @override
  String get settingsAddAccountHint =>
      'Add manual accounts, bank links, or wallets.';

  @override
  String get settingsManageBankConnectionsHint =>
      'Connect Plaid banks or add Solana wallets.';

  @override
  String get deleteAccountNotice =>
      'Deleting your account is permanent. It cannot be undone and your data cannot be recovered.';

  @override
  String get deleteAccountWhatIsDeletedTitle => 'What gets deleted';

  @override
  String get deleteAccountWhatIsDeletedPlans =>
      'Every plan, household and business you own, with their accounts, transactions, envelopes, books and tax profiles.';

  @override
  String get deleteAccountWhatIsDeletedLinks =>
      'Your bank and wallet connections. Linked banks are disconnected.';

  @override
  String get deleteAccountWhatIsDeletedProfile =>
      'Your sign-in, settings and Money guide conversations.';

  @override
  String get deleteAccountSubscriptionHint =>
      'If you have OpenBudget Plus, cancel it first so you are not charged again. Subscriptions bought in the App Store or Google Play are cancelled in the store.';

  @override
  String get deleteAccountButton => 'Delete My Account';

  @override
  String get deleteAccountConfirmTitle => 'Delete your account?';

  @override
  String get deleteAccountConfirmBody =>
      'Your account and all of its data will be deleted now. This cannot be undone.';

  @override
  String get deleteAccountConfirmButton => 'Delete Forever';

  @override
  String get deleteAccountSubscriptionActive =>
      'Cancel your OpenBudget Plus subscription before deleting your account.';

  @override
  String get deleteAccountFailed =>
      'Could not delete your account. Please try again.';

  @override
  String get settingsCouldNotOpenLink => 'Could not open the link.';

  @override
  String get transactionCategoryLabel => 'Category';

  @override
  String get transactionAccountLabel => 'Account';

  @override
  String get transactionDateLabel => 'Date';

  @override
  String get addAccountConnectWallet => 'Add a crypto wallet';

  @override
  String get addAccountUnlinkedTitle => 'Add Unlinked Account';

  @override
  String get addAccountSelectAccountType => 'Select Account Type';

  @override
  String get addAccountSuccessTitle => 'Account Added';

  @override
  String get addAccountSuccessHeadline => 'Success!';

  @override
  String get addAccountSuccessAddAnother => 'Add another';

  @override
  String get addAccountSelectTypePlaceholder => 'Select account type...';

  @override
  String get addAccountLoadingInstitutions => 'Loading institutions...';

  @override
  String get dialogNext => 'Next';

  @override
  String get loadingTitle => 'Loading...';

  @override
  String get loadingHint => 'This might take a few seconds.';

  @override
  String get addAccountPopularOptions => 'Popular Options';

  @override
  String get searchResults => 'Search Results';

  @override
  String get addAccountSearchForBank => 'Search for your bank';

  @override
  String get addAccountSearchByInstitutionName => 'Search by institution name';

  @override
  String get addAccountSearchHint =>
      'Search by institution name or web address (URL)';

  @override
  String get addAccountNoInstitutionsFound =>
      'No institutions found. Try another name or add an unlinked account.';

  @override
  String get orText => 'or';

  @override
  String get addAccountAddUnlinked => 'Add an Unlinked Account';

  @override
  String get addAccountWalletIncludeInBudgetTotals =>
      'Include in budget totals';

  @override
  String get addAccountWalletIntro =>
      'Add your Solana wallet to track transfers, swaps, and holdings in one place.';

  @override
  String get addAccountUnlinkedIntro =>
      'Bank connections are currently unavailable in this build, so let\'s set up an unlinked account.';

  @override
  String get addAccountNicknameQuestion => 'Give it a nickname';

  @override
  String get addAccountNicknameHint => 'Enter nickname';

  @override
  String get addAccountTypeQuestion => 'What type of account are you adding?';

  @override
  String get addAccountWalletAutoSyncHint =>
      'OpenBudget will auto-sync transactions and holdings after wallet setup. You can tag and categorize activity in account details.';

  @override
  String get addAccountWalletAddressQuestion =>
      'What is your Solana wallet address?';

  @override
  String get addAccountWalletAddressExample => 'e.g. 5xQf...w8bP';

  @override
  String get addAccountWalletPublicAddressOnly =>
      'Only public wallet addresses are supported.';

  @override
  String get addAccountBalanceQuestion =>
      'What is your current account balance?';

  @override
  String get addAccountBalanceExample => '5000';

  @override
  String get addAccountSectionCashAccounts => 'Cash Accounts';

  @override
  String get addAccountSectionCashAccountsHint =>
      'Cash accounts hold funds you already own and can spend immediately.';

  @override
  String get addAccountSectionCreditAccounts => 'Credit Accounts';

  @override
  String get addAccountSectionCreditAccountsHint =>
      'A credit account lets you spend borrowed money that you\'ll need to repay later, often with interest.';

  @override
  String get addAccountTypeLineOfCredit => 'Line of Credit';

  @override
  String get addAccountSectionMortgagesAndLoans => 'Mortgages and Loans';

  @override
  String get addAccountSectionMortgagesAndLoansHint =>
      'Accounts that have an outstanding balance you\'re currently paying off, and aren\'t spending from.';

  @override
  String get addAccountTypeMortgage => 'Mortgage';

  @override
  String get addAccountTypeAutoLoan => 'Auto Loan';

  @override
  String get addAccountTypeStudentLoan => 'Student Loan';

  @override
  String get addAccountTypePersonalLoan => 'Personal Loan';

  @override
  String get addAccountTypeMedicalDebt => 'Medical Debt';

  @override
  String get addAccountTypeOtherDebt => 'Other Debt';

  @override
  String get addAccountSectionTrackingAccounts => 'Tracking Accounts';

  @override
  String get addAccountSectionTrackingAccountsHint =>
      'Accounts that hold money you don\'t plan to spend soon, such as investments or loans.';

  @override
  String get addAccountTypeAssetExample => 'Asset (e.g. Investment)';

  @override
  String get addAccountTypeLiability => 'Liability';

  @override
  String get addAccountSectionDigitalAssets => 'Digital Assets';

  @override
  String get addAccountSectionDigitalAssetsHint =>
      'Track a Solana wallet with automatic transaction history and asset valuations.';

  @override
  String get addAccountTypeSolanaWallet => 'Solana Wallet';

  @override
  String get accountEditNicknameLabel => 'Account Nickname';

  @override
  String get accountEditNicknameHint => 'Daily';

  @override
  String get accountEditNotesLabel => 'Account Notes';

  @override
  String get accountEditNotesHint => 'Enter a memo...';

  @override
  String get accountEditAdjustmentHint =>
      'An adjustment transaction will be created automatically if you change this amount.';

  @override
  String get accountEditBankConnection => 'Bank Connection';

  @override
  String get accountEditLinkAccountUnavailable =>
      'Link an Account (Unavailable)';

  @override
  String get accountEditLinkAccountUnavailableHint =>
      'Bank connections are currently unavailable in this build. Add or manage unlinked accounts instead.';

  @override
  String get accountListAllTransactions => 'All transactions';

  @override
  String get accountDetailBudgetAccount => 'Budget Account';

  @override
  String get accountDetailTrackingAccount => 'Tracking Account';

  @override
  String get accountDetailSelect => 'Select';

  @override
  String get accountDetailHideReconciled => 'Hide Reconciled';

  @override
  String get accountDetailLinkAccountUnavailable =>
      'Link Account (Unavailable)';

  @override
  String get accountDetailLoanOverview => 'Overview';

  @override
  String get accountDetailLoanActivity => 'Activity';

  @override
  String get accountDetailLoanBalance => 'Balance';

  @override
  String get accountDetailLoanPaid => 'Paid';

  @override
  String get accountDetailLoanTotalBorrowed => 'Total Borrowed';

  @override
  String get accountDetailLoanPayoffOverview => 'Loan Payoff Overview';

  @override
  String get accountDetailLoanOneMonth => 'Account Detail Loan One Month';

  @override
  String get accountDetailLoanMonthlyTarget => 'Monthly Target';

  @override
  String get accountDetailLoanDueEvery => 'Due Every';

  @override
  String get accountDetailLoanMonthly => 'Monthly';

  @override
  String get accountDetailLoanDebtFreeDate => 'Debt Free Date';

  @override
  String get accountDetailLoanCreateTarget => 'Create Target';

  @override
  String get accountDetailLoanEditTarget => 'Edit Target';

  @override
  String get accountDetailLoanDetails => 'Loan Details';

  @override
  String get accountDetailLoanInterestRate => 'Interest Rate';

  @override
  String get accountDetailLoanInterestRateValue => '3%';

  @override
  String get accountDetailLoanMonthlyMinimum => 'Monthly Minimum';

  @override
  String get accountDetailNotFound => 'Account not found.';

  @override
  String get accountDetailWalletLoadError => 'Failed to load wallet metadata.';

  @override
  String get accountDetailWalletNotAttached =>
      'No Solana wallet is attached to this account yet.';

  @override
  String get accountDetailWalletSyncFailed =>
      'Wallet sync failed. Check server logs.';

  @override
  String get accountDetailWalletSyncing => 'Syncing';

  @override
  String get accountDetailWalletSync => 'Sync';

  @override
  String get accountDetailWalletEstimatedValue => 'Estimated Value';

  @override
  String get accountDetailWalletAddressCopied => 'Wallet address copied.';

  @override
  String get accountDetailWalletCopy => 'Copy';

  @override
  String get accountDetailWalletFungibleAssets => 'Fungible Assets';

  @override
  String get accountDetailWalletNftAssets => 'NFT Assets';

  @override
  String get accountDetailWalletValuationCoverage => 'Valuation Coverage';

  @override
  String get accountDetailWalletUnpricedAssets => 'Unpriced Assets';

  @override
  String get accountDetailWalletUnrealizedPnl => 'Unrealized P&L';

  @override
  String get accountDetailWalletRealizedPnl => 'Realized P&L';

  @override
  String get accountDetailWalletTaggedTransactions => 'Tagged Transactions';

  @override
  String get accountDetailWalletLastActivity => 'Last Activity';

  @override
  String get accountDetailWalletNoActivity => 'No activity';

  @override
  String get accountDetailWalletTaxYearPnl => 'Tax Year P&L';

  @override
  String get accountDetailWalletEstimated => '(estimated)';

  @override
  String get accountDetailWalletTaxYearLoadError =>
      'Could not load tax-year summary.';

  @override
  String get accountDetailWalletNoDisposalsYet => 'No disposals yet';

  @override
  String get accountDetailWalletNoDisposalsHint =>
      'Tax-year summaries will appear after taxable disposal activity is detected.';

  @override
  String get accountDetailWalletHoldings => 'Holdings';

  @override
  String get accountDetailWalletHoldingsHint =>
      'Token balances with current valuation and detected programs.';

  @override
  String get accountDetailWalletHideDustAssets => 'Hide dust assets (< \$0.01)';

  @override
  String get accountDetailWalletHoldingsLoadError => 'Failed to load holdings.';

  @override
  String get accountDetailWalletNoHoldingsFound => 'No holdings found';

  @override
  String get accountDetailWalletNoHoldingsHint =>
      'Run a sync to fetch tokens and NFTs for this wallet.';

  @override
  String get accountDetailWalletOnlyDustAssets => 'Only dust assets found';

  @override
  String get accountDetailWalletOnlyDustAssetsHint =>
      'Turn off the dust filter to inspect very small-value token balances.';

  @override
  String get accountDetailWalletTransactionHistory => 'Transaction History';

  @override
  String get accountDetailWalletTransactionHistoryHint =>
      'Parsed activity with program context and editable labels.';

  @override
  String get accountDetailWalletTransactionSearchHint =>
      'Search description, category, tags, memo';

  @override
  String get accountDetailWalletNeedsCategory => 'Needs category';

  @override
  String get accountDetailWalletTransactionsLoadError =>
      'Failed to load transactions.';

  @override
  String get accountDetailWalletNoTransactionsYet => 'No transactions yet';

  @override
  String get accountDetailWalletNoTransactionsHint =>
      'Run a sync to import transaction history from the wallet.';

  @override
  String get accountDetailWalletNoTransactionsMatch =>
      'No transactions match filters';

  @override
  String get accountDetailWalletNoTransactionsMatchHint =>
      'Adjust search terms or disable the category filter.';

  @override
  String get accountDetailWalletEditMetadataTitle =>
      'Edit Transaction Metadata';

  @override
  String get accountDetailWalletTagsCommaSeparated => 'Tags (comma separated)';

  @override
  String get accountDetailWalletMetadataUpdated =>
      'Transaction metadata updated.';

  @override
  String get accountDetailWalletMetadataUpdateError =>
      'Could not update transaction metadata.';

  @override
  String get accountDetailWalletNft => 'NFT';

  @override
  String get accountDetailWalletStalePrice => 'Stale price';

  @override
  String get accountDetailWalletUnpriced => 'Unpriced';

  @override
  String get accountDetailWalletNoValuationSource => 'No valuation source';

  @override
  String get accountDetailWalletEditMetadataTooltip => 'Edit metadata';

  @override
  String get accountDetailLoanTarget => 'Loan Target';

  @override
  String get accountDetailLoanMonthlyPayment => 'Monthly payment';

  @override
  String get accountDetailReconcileMatchQuestion =>
      'Does this match your bank balance?';

  @override
  String get dialogYes => 'Yes';

  @override
  String get dialogNo => 'No';

  @override
  String get spendingByPayeeMonth => 'Month';

  @override
  String get spendingByPayeePreset => 'Preset';

  @override
  String get spendingByPayeePresetRange => 'Preset Range';

  @override
  String get editPlanCostToBeMe => 'Cost to Be Me';

  @override
  String get editPlanMonthlyTargets => 'Monthly Targets';

  @override
  String get editPlanMonthlyIncome => 'Monthly Income';

  @override
  String get editPlanCostPromptTitle => 'What does it cost to be you?';

  @override
  String get editPlanCostPromptSubtitle =>
      'Your targets add up to one simple number: everything you plan to spend and save each month.';

  @override
  String get editPlanNewGroup => 'New Group';

  @override
  String get editPlanReorder => 'Reorder';

  @override
  String get editPlanDetails => 'Details';

  @override
  String get editPlanCategoryGroupName => 'Category Group Name';

  @override
  String get editPlanHide => 'Hide';

  @override
  String get editPlanDelete => 'Delete';

  @override
  String get editPlanHideGroupDialogDescription =>
      'Hidden categories are moved to a group at the bottom of your plan.';

  @override
  String get editPlanHideGroupAndCategories => 'Hide Group and Categories';

  @override
  String get editPlanCategoryGroupHidden => 'Category group hidden.';

  @override
  String get editPlanHideGroupError => 'Unable to hide category group.';

  @override
  String get editPlanDeleteGroupError => 'Unable to delete category group.';

  @override
  String get editPlanMoveUp => 'Move up';

  @override
  String get editPlanMoveDown => 'Move down';

  @override
  String get editPlanAddEnvelope => 'Add envelope';

  @override
  String get editPlanGroupDetails => 'Group details';

  @override
  String get editPlanAddTarget => 'Add Target';

  @override
  String get planTitle => 'Plan';

  @override
  String get editPlanTitle => 'Edit Plan';

  @override
  String get budgetDetailCategories => 'Categories';

  @override
  String get budgetDetailSpotlight => 'Spotlight';

  @override
  String get budgetDetailCoverOverspendingTitle => 'Cover Overspending';

  @override
  String get budgetDetailAllOverspendingCovered =>
      'All overspending is covered.';

  @override
  String get budgetDetailCoverButton => 'Cover';

  @override
  String get budgetDetailCovering => 'Covering...';

  @override
  String get reviewTransactionsUpdateCategoryError =>
      'Could not update transaction category.';

  @override
  String get reviewTransactionsDeleteSelected => 'Delete selected';

  @override
  String get reviewTransactionsNoTransactions => 'No Transactions';

  @override
  String get reviewTransactionsSingleNewTransaction => '1 New Transaction';

  @override
  String get reviewTransactionsSubtitle =>
      'Approve or categorize new transactions';

  @override
  String get reviewTransactionsAllDoneTitle => 'You\'re All Done!';

  @override
  String get reviewTransactionsAllDoneSubtitle =>
      'Return to Accounts to see all of your transactions.';

  @override
  String get reviewTransactionsUncategorized => 'Uncategorized';

  @override
  String get reviewTransactionsSelectCategory => 'Select category';

  @override
  String get reviewTransactionsApprove => 'Approve';

  @override
  String get reviewTransactionsCategorize => 'Categorize';

  @override
  String get reviewTransactionsClear => 'Clear';

  @override
  String get moreTitle => 'More';

  @override
  String get setGoalCadenceWeekly => 'Weekly';

  @override
  String get setGoalCadenceMonthly => 'Monthly';

  @override
  String get setGoalCadenceYearly => 'Yearly';

  @override
  String get setGoalCadenceCustom => 'Custom';

  @override
  String get setGoalAmount => 'Amount';

  @override
  String get setGoalINeed => 'I need';

  @override
  String get setGoalBy => 'By';

  @override
  String get setGoalLastDayOfMonth => 'Last Day of the Month';

  @override
  String get setGoalNextMonthINeedTo => 'Next month I want to';

  @override
  String get setGoalIWantTo => 'I want to';

  @override
  String get setGoalDueOn => 'Due on';

  @override
  String get setGoalRepeats => 'Repeats';

  @override
  String get setGoalEvery => 'Every';

  @override
  String get setGoalMonth => 'Month';

  @override
  String get setGoalYear => 'Year';

  @override
  String get setGoalSaveTarget => 'Save Target';

  @override
  String settingsPlanCurrencyDetail(String currencyCode) {
    return 'Plan currency: $currencyCode';
  }

  @override
  String settingsDisplayCurrencyDetail(String currencyCode) {
    return 'Display currency: $currencyCode';
  }

  @override
  String settingsOwner(String ownerLabel) {
    return 'Owner: $ownerLabel';
  }

  @override
  String settingsUpdated(String lastUpdatedLabel) {
    return 'Updated: $lastUpdatedLabel';
  }

  @override
  String addAccountSuccessMessage(String accountTypeLabel) {
    return '$accountTypeLabel account added to OpenBudget.';
  }

  @override
  String accountDetailLoanPaidOff(String percent) {
    return '$percent%\\nPaid Off';
  }

  @override
  String accountDetailLoanPayoffEstimate(String duration) {
    return 'You\'ll pay off your loan in $duration if you pay the minimum every month.';
  }

  @override
  String accountDetailLoanManyMonths(int count) {
    return '$count months';
  }

  @override
  String accountDetailLoanInMonth(int month) {
    return 'In $month';
  }

  @override
  String accountDetailWalletSyncSummary(
    int transactions,
    int holdings,
    int coveredHoldings,
    String coveragePercentText,
    int unpricedHoldings,
    int coveredNfts,
    int nftCount,
    int unpricedNfts,
    Object holdingCount,
  ) {
    return 'Synced $transactions transactions and $holdings holdings. Coverage $coveredHoldings/$holdingCount$coveragePercentText, $unpricedHoldings unpriced. NFTs $coveredNfts/$nftCount, $unpricedNfts unpriced.';
  }

  @override
  String accountDetailWalletTxCount(int transactions) {
    return '$transactions tx';
  }

  @override
  String accountDetailWalletSuggestedCategory(String category) {
    return 'Suggested: $category';
  }

  @override
  String accountDetailWalletUnits(String units) {
    return '$units units';
  }

  @override
  String accountDetailWalletConfidence(String confidence) {
    return '$confidence confidence';
  }

  @override
  String accountDetailWalletBasis(String amount) {
    return 'Basis $amount';
  }

  @override
  String accountDetailWalletPnl(String value, String suffix) {
    return 'P&L $value$suffix';
  }

  @override
  String accountDetailWalletPricePerToken(String amount) {
    return '@ $amount';
  }

  @override
  String accountDetailWalletPnlValue(String value) {
    return 'P&L $value';
  }

  @override
  String accountDetailWalletTaxYear(int year) {
    return 'Tax $year';
  }

  @override
  String accountDetailReconcileMatchTitle(String balance) {
    return 'Your cleared balance in OpenBudget is $balance';
  }

  @override
  String spendingByPayeeLastMonths(int count) {
    return 'Last $count Months';
  }

  @override
  String editPlanEnvelopeCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count envelopes',
      one: '1 envelope',
    );
    return '$_temp0';
  }

  @override
  String editPlanDeleteCategoryGroupConfirm(
    String groupName,
    String envelopeSummary,
    String allocated,
  ) {
    return 'Delete category group \"$groupName\"?\\n\\n$envelopeSummary\\n$allocated allocated';
  }

  @override
  String budgetDetailNeedsToCover(String amount) {
    return 'Needs $amount to get back to zero';
  }

  @override
  String budgetDetailCoverOverspent(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Categories',
      one: 'Category',
    );
    return 'Cover $count overspent $_temp0';
  }

  @override
  String reviewTransactionsSelectedTitle(int count) {
    return '$count Selected';
  }

  @override
  String reviewTransactionsNewTransactions(int count) {
    return '$count New Transactions';
  }

  @override
  String reviewTransactionsSelectedAmount(int count, String amount) {
    return '$count selected • $amount';
  }

  @override
  String setGoalSetAsideAnother(String amount) {
    return 'Set aside another $amount';
  }

  @override
  String get routerScreenLoadError => 'We couldn\'t open this screen.';

  @override
  String routerPageNotFound(String error) {
    return 'Page not found: $error';
  }

  @override
  String get editPlanLoadError => 'Could not load your plan';

  @override
  String get budgetDetailCoverOverspendingError =>
      'Could not cover overspending.';

  @override
  String get accountsMoreActions => 'More actions';

  @override
  String get accountsDismissNotification => 'Dismiss notification';

  @override
  String get accountsClosedBadge => 'Closed';

  @override
  String get accountsSynced => 'Synced';

  @override
  String get accountsNeedsAttention => 'Needs attention';

  @override
  String get accountsBackAction => 'Go back';

  @override
  String get accountsCloseAction => 'Close';

  @override
  String accountsShowUnclearedTransactions(int count) {
    return 'Show $count uncleared transactions';
  }

  @override
  String get accountsNoLoanActivity => 'No loan activity yet';

  @override
  String get accountsLoanPayments => 'Payments';

  @override
  String get accountsLoanOtherActivity => 'Other Activity';

  @override
  String get accountsUnknown => 'Unknown';

  @override
  String get accountsNoHoldings => 'No holdings';

  @override
  String accountsTaxYear(int year) {
    return 'Tax $year';
  }

  @override
  String accountsTaxableTransactions(int count) {
    return '$count taxable tx';
  }

  @override
  String accountsProceeds(String amount) {
    return 'Proceeds $amount';
  }

  @override
  String accountsBasis(String amount) {
    return 'Basis $amount';
  }

  @override
  String get accountsUnknownProgram => 'Unknown program';

  @override
  String get accountsSuggestedSwaps => 'Swaps';

  @override
  String get accountsSuggestedStaking => 'Staking';

  @override
  String get accountsSuggestedNft => 'NFT';

  @override
  String get accountsSuggestedLending => 'Lending';

  @override
  String get accountsSuggestedIncome => 'Income';

  @override
  String get accountsSuggestedTransfers => 'Transfers';

  @override
  String get accountsLinkUnavailableMessage =>
      'Bank connections are currently unavailable in this build. Use unlinked accounts instead.';

  @override
  String get accountsToggleBalanceSign => 'Toggle positive or negative balance';

  @override
  String get accountsLinkedMobileOnly =>
      'Linked connections are only available on iOS/Android right now. Add an unlinked account instead.';

  @override
  String accountsLinkedNotCompleted(String institution) {
    return 'Linked connections for \"$institution\" were not completed. Add an unlinked account instead.';
  }

  @override
  String get accountsLinkedNothingImported =>
      'No accounts were imported from this connection. Add an unlinked account instead.';

  @override
  String accountsLinkedUnavailable(String institution) {
    return 'Linked connections for \"$institution\" are currently unavailable. Add an unlinked account instead.';
  }

  @override
  String get accountsAddExistingError =>
      'Unable to add this account to the current budget.';

  @override
  String get accountsMyAccounts => 'My accounts';

  @override
  String get accountsAddExistingAccountHint =>
      'Add this existing account to this budget';

  @override
  String accountsInstitutionLabel(String institution) {
    return 'Institution: $institution';
  }

  @override
  String get authLoginHeadline => 'Welcome back';

  @override
  String get authLoginSubtitle => 'Continue building better money habits.';

  @override
  String get authShowPassword => 'Show password';

  @override
  String get authHidePassword => 'Hide password';

  @override
  String authStepProgress(int step, int total) {
    return 'Step $step of $total';
  }

  @override
  String get homeLoadingBudgets => 'Loading budgets';

  @override
  String get homeNoBudgetsHint =>
      'Start a plan for this month and give every dollar a job.';

  @override
  String settingsLastUpdated(String label) {
    return 'Last updated: $label';
  }

  @override
  String get settingsLoading => 'Loading settings';

  @override
  String get budgetStatusOverspent => 'Overspent';

  @override
  String get budgetStatusFunded => 'Funded';

  @override
  String get budgetStatusUnderfunded => 'Underfunded';

  @override
  String budgetEnvelopeProgress(int percent) {
    return '$percent% funded';
  }

  @override
  String budgetEnvelopeCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count envelopes',
      one: '1 envelope',
    );
    return '$_temp0';
  }

  @override
  String budgetReviewTransactions(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Review $count transactions',
      one: 'Review 1 transaction',
    );
    return '$_temp0';
  }

  @override
  String budgetCoverOverspentCategories(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Cover $count overspent categories',
      one: 'Cover 1 overspent category',
    );
    return '$_temp0';
  }

  @override
  String budgetCategoryAllocated(String amount) {
    return '$amount allocated';
  }

  @override
  String budgetGoalTarget(String amount) {
    return 'Target: $amount';
  }

  @override
  String budgetGoalMonthly(String amount) {
    return 'Monthly: $amount';
  }

  @override
  String budgetGoalTargetBy(String amount, String date) {
    return 'Target: $amount by $date';
  }

  @override
  String get budgetBackspaceLabel => 'Delete digit';

  @override
  String budgetDayOfMonth(int day) {
    return 'Day $day';
  }

  @override
  String get transactionsLoading => 'Loading transactions';

  @override
  String get payeesLoading => 'Loading payees';

  @override
  String get rulesLoading => 'Loading rules';

  @override
  String get transactionsBack => 'Back';

  @override
  String get transactionsSearchClear => 'Clear search';

  @override
  String get transactionsUnknownPayee => 'Unknown payee';

  @override
  String get transactionsUnknownEnvelope => 'Unknown envelope';

  @override
  String get reportsAgeOfMoneyHint =>
      'How long your money lasts after it arrives';

  @override
  String get reportsAgeOfMoneyTitle => 'Age of Money';

  @override
  String reportsDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count days',
      one: '1 day',
    );
    return '$_temp0';
  }

  @override
  String get reportsLoading => 'Adding up the month…';

  @override
  String get reportsNetWorthCurrent => 'Right now';

  @override
  String get reportsNetWorthExplainerBody =>
      'Net worth adds up every active account in this plan: what you own minus what you owe. Think of it as a snapshot of today, not a score.';

  @override
  String get reportsNetWorthExplainerTitle => 'What net worth counts';

  @override
  String get reportsNextMonth => 'Next month';

  @override
  String get reportsOtherCategories => 'Other categories';

  @override
  String get reportsPositiveInflowTotal => 'Income this period';

  @override
  String get reportsPreviousMonth => 'Previous month';

  @override
  String recurringCalendarDayCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count scheduled items',
      one: '1 scheduled item',
    );
    return '$_temp0';
  }

  @override
  String get recurringActiveLabel => 'Active';

  @override
  String get recurringLoading => 'Fetching the schedule…';

  @override
  String get recurringNextMonth => 'Next month';

  @override
  String get recurringPausedLabel => 'Paused';

  @override
  String get recurringPostedLabel => 'Posted';

  @override
  String get recurringPreviousMonth => 'Previous month';

  @override
  String get recurringSavingLabel => 'Saving…';

  @override
  String get recurringScheduledLabel => 'Scheduled';

  @override
  String get recurringSummaryTitle => 'Scheduled totals';

  @override
  String get reportsChartEmptyMessage =>
      'Add a few transactions and this drawing fills in.';

  @override
  String get reportsChartEmptyTitle => 'Nothing to chart yet';

  @override
  String reportsChartSeriesEntry(String label, String amount) {
    return '$label: $amount';
  }

  @override
  String reportsChartSummary(String title, String entries) {
    return '$title. $entries';
  }

  @override
  String get moreTaxes => 'Taxes';

  @override
  String get taxOverviewTitle => 'Taxes';

  @override
  String get taxOverviewLoading => 'Loading your tax report';

  @override
  String get taxOverviewLoadError => 'We couldn\'t load your tax report.';

  @override
  String get taxProfileLoadError => 'We couldn\'t load your tax profile.';

  @override
  String get taxSetupTitle => 'Set up taxes';

  @override
  String get taxSetupMessage =>
      'Choose your country and how you file, then tag envelopes and transactions so OpenBudget can work out your tax position.';

  @override
  String get taxSetupAction => 'Set up taxes';

  @override
  String get taxRulesUnavailableTitle => 'No rates for this year';

  @override
  String get taxRulesUnavailableMessage =>
      'OpenBudget doesn\'t have the tax rates for this year yet. Try another year.';

  @override
  String taxYearLabel(int year) {
    return 'Tax year $year';
  }

  @override
  String get taxPreviousYear => 'Previous tax year';

  @override
  String get taxNextYear => 'Next tax year';

  @override
  String get taxBalanceDue => 'Balance due';

  @override
  String get taxRefundDue => 'Refund due';

  @override
  String get taxNothingToPay => 'Nothing to pay';

  @override
  String get taxTotalLiability => 'Total tax';

  @override
  String get taxAlreadyPaid => 'Already paid';

  @override
  String taxUncategorizedCount(int count) {
    return 'Uncategorized: $count';
  }

  @override
  String get taxUncategorizedHint =>
      'Tag these transactions to include them in your report.';

  @override
  String taxConvertedEntries(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count entries converted at their transaction date rates',
      one: '1 entry converted at its transaction date rate',
    );
    return '$_temp0';
  }

  @override
  String get taxLiabilitiesTitle => 'Tax due';

  @override
  String get taxLiabilitiesEmpty => 'No tax is due for this year.';

  @override
  String get taxBandsShow => 'Show how this was worked out';

  @override
  String get taxBandsHide => 'Hide how this was worked out';

  @override
  String taxBandRate(String rate) {
    return '$rate%';
  }

  @override
  String get taxBandBaseColumn => 'Taxable';

  @override
  String get taxBandTaxColumn => 'Tax';

  @override
  String get taxReportLinesTitle => 'Report lines';

  @override
  String get taxReportLinesEmpty =>
      'No categorised lines yet. Tag envelopes or transactions to fill this in.';

  @override
  String taxEntryCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count entries',
      one: '1 entry',
      zero: 'No entries',
    );
    return '$_temp0';
  }

  @override
  String get taxOpportunitiesTitle => 'Ways to pay less';

  @override
  String taxOpportunitySaving(String amount) {
    return 'Estimated saving $amount';
  }

  @override
  String taxOpportunityDeadline(String date) {
    return 'Act by $date';
  }

  @override
  String get taxOpportunitySource => 'Guidance';

  @override
  String get taxExportTitle => 'Take it to your accountant';

  @override
  String get taxExportMessage =>
      'A ZIP with this tax year\'s summary and every line behind it. The download link works for 10 minutes.';

  @override
  String get taxExportButton => 'Export tax summary';

  @override
  String get taxExportPreparing => 'Preparing your download';

  @override
  String get taxExportFailed =>
      'We couldn\'t prepare your download. Check your connection and try again.';

  @override
  String get taxExportOpenFailed =>
      'Your download is ready, but this device wouldn\'t open it. Try again in a moment.';

  @override
  String get taxUpcomingTitle => 'Upcoming';

  @override
  String get taxUpcomingKindFiling => 'Filing';

  @override
  String get taxUpcomingKindPayment => 'Payment';

  @override
  String get taxUpcomingKindFilingAndPayment => 'Filing and payment';

  @override
  String taxUpcomingDaysLeft(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'In $count days',
      one: 'Due tomorrow',
      zero: 'Due today',
    );
    return '$_temp0';
  }

  @override
  String taxUpcomingPeriod(String period) {
    return 'For $period';
  }

  @override
  String get taxUpcomingDependsOnProfile => 'Based on your tax profile';

  @override
  String taxUpcomingMoved(String date) {
    return 'Moved from $date, a weekend or holiday';
  }

  @override
  String get taxUpcomingInferredBadge => 'Date not confirmed by the authority';

  @override
  String taxUpcomingSource(String citation) {
    return 'Source: $citation';
  }

  @override
  String get taxUpcomingSourceHint => 'Opens the authority\'s page';

  @override
  String taxUpcomingShowAll(int count) {
    return 'Show all $count dates';
  }

  @override
  String get taxUpcomingShowFewer => 'Show fewer dates';

  @override
  String get taxUpcomingEmpty => 'No filing or payment dates in the next year.';

  @override
  String get taxUpcomingLoadError => 'We couldn\'t load your upcoming dates.';

  @override
  String taxUniversalIntroTitle(String country) {
    return 'No full tax rules for $country yet';
  }

  @override
  String get taxUniversalIntroMessage =>
      'OpenBudget can\'t work out what you owe here yet. It can show your tax year, the rates we know about, and a summary of your records to hand to an accountant.';

  @override
  String taxUniversalYearLabel(String label) {
    return 'Tax year $label';
  }

  @override
  String taxUniversalYearPeriod(String start, String end) {
    return '$start to $end';
  }

  @override
  String get taxUniversalYearLoading => 'Finding your tax year';

  @override
  String get taxSummaryTitle => 'Your year so far';

  @override
  String get taxSummaryIncome => 'Income this tax year';

  @override
  String get taxSummaryExpenses => 'Expenses';

  @override
  String get taxSummaryReliefs => 'Reliefs';

  @override
  String get taxSummaryTaxPaid => 'Tax already paid';

  @override
  String taxSummarySalesTaxCollected(String tax) {
    return '$tax collected';
  }

  @override
  String taxSummarySalesTaxPaid(String tax) {
    return '$tax paid';
  }

  @override
  String get taxSummaryLoadError => 'We couldn\'t load your summary.';

  @override
  String get taxSummaryDisclaimer =>
      'This summarises what you\'ve recorded in OpenBudget. It is not a tax return. Guidance only, not tax advice. Check figures with a qualified adviser before filing.';

  @override
  String taxIndirectTitle(String tax) {
    return '$tax rates';
  }

  @override
  String get taxIndirectKindVat => 'VAT';

  @override
  String get taxIndirectKindGst => 'GST';

  @override
  String get taxIndirectKindSalesTax => 'Sales tax';

  @override
  String get taxIndirectKindConsumptionTax => 'Consumption tax';

  @override
  String get taxIndirectKindNone => 'VAT or sales tax';

  @override
  String taxIndirectLocalName(String name) {
    return 'Known locally as $name';
  }

  @override
  String taxIndirectNone(String country) {
    return '$country doesn\'t charge VAT or sales tax.';
  }

  @override
  String get taxIndirectUnknown =>
      'We haven\'t looked up the VAT or sales tax rates for this country yet.';

  @override
  String get taxIndirectNoRateForYear =>
      'We don\'t have a rate for this tax year.';

  @override
  String taxRatePercent(String rate) {
    return '$rate%';
  }

  @override
  String taxRateAppliesTo(String scope) {
    return 'Applies to $scope';
  }

  @override
  String taxRateSince(String date) {
    return 'In force since $date';
  }

  @override
  String taxRateSource(String name) {
    return 'Source: $name';
  }

  @override
  String taxRateSourceOpen(String title) {
    return 'Open source: $title';
  }

  @override
  String get taxRegistrationThresholdTitle => 'Registration threshold';

  @override
  String taxRegistrationThresholdPeriod(String period) {
    String _temp0 = intl.Intl.selectLogic(
      period,
      {
        'annualTurnover': 'a year in turnover',
        'rolling12Months': 'in turnover over any 12 months',
        'calendarYear': 'in turnover in a calendar year',
        'fourConsecutiveQuarters': 'in turnover over four quarters in a row',
        'annualTurnoverGoodsOnly': 'a year in turnover from goods',
        'annualTurnoverSmallBusinessExclusion':
            'a year in turnover, with a small-business exclusion',
        'other': 'in turnover',
      },
    );
    return '$_temp0';
  }

  @override
  String get taxGradePrimaryBadge => 'From the tax authority';

  @override
  String get taxGradeInferredBadge => 'Our best estimate';

  @override
  String get taxGradeBackgroundBadge => 'Background information';

  @override
  String get taxRegionalRatesTitle => 'Rates by region';

  @override
  String get taxRegionalRatesHint => 'Some regions add their own tax on top.';

  @override
  String get taxAuthorityTitle => 'Tax authority';

  @override
  String taxAuthorityOpen(String name) {
    return 'Open the $name website';
  }

  @override
  String get taxLinkOpenFailed =>
      'We couldn\'t open that page. Try again in a moment.';

  @override
  String taxUniversalCaveatSecondary(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other:
          '$count of the figures above come from secondary sources, not the tax authority\'s own pages.',
      one: 'One of the figures above comes from a secondary source, not the tax authority\'s own pages.',
    );
    return '$_temp0';
  }

  @override
  String taxUniversalCaveatAssumed(String country) {
    return 'The tax year and, for companies, the year-end date are defaults OpenBudget assumed for $country. Check them with the tax authority before you file.';
  }

  @override
  String get taxResearchNotesTitle => 'Research notes';

  @override
  String get taxResearchNotesHint =>
      'The notes behind these figures, as our researchers wrote them.';

  @override
  String taxUniversalVerifiedOn(String date) {
    return 'Country facts checked on $date';
  }

  @override
  String get taxHowWorkedOutTitle => 'How this was worked out';

  @override
  String taxRulesVerifiedOn(String date) {
    return 'Rates checked on $date';
  }

  @override
  String get taxAssumptionsTitle => 'Assumptions';

  @override
  String get taxSourcesTitle => 'Sources';

  @override
  String get taxDisclaimer =>
      'Guidance only, not tax advice. Check figures with a qualified adviser before filing.';

  @override
  String get taxPreviewBanner =>
      'Preview: these figures have not yet been checked by a tax professional.';

  @override
  String get taxUnverifiedTitle => 'What we could not verify';

  @override
  String get taxSecondarySourceBadge => 'From a secondary source';

  @override
  String get taxAnnouncedBadge => 'Announced, not yet law';

  @override
  String get taxProfileTitle => 'Tax profile';

  @override
  String get taxProfileLoading => 'Loading your tax profile';

  @override
  String get taxProfileSave => 'Save profile';

  @override
  String get taxProfileSaved => 'Tax profile saved';

  @override
  String get taxProfileSaveError => 'We couldn\'t save your tax profile.';

  @override
  String taxProfileSummary(String jurisdiction, String entity) {
    return '$jurisdiction · $entity';
  }

  @override
  String get taxCountryLabel => 'Country';

  @override
  String get taxEntityKindLabel => 'Entity kind';

  @override
  String get taxEntityIndividual => 'Individual';

  @override
  String get taxEntitySoleTrader => 'Sole trader';

  @override
  String get taxEntityCompany => 'Company';

  @override
  String get taxJurisdictionGb => 'United Kingdom';

  @override
  String get taxJurisdictionUs => 'United States';

  @override
  String get taxJurisdictionNg => 'Nigeria';

  @override
  String get taxJurisdictionDe => 'Germany';

  @override
  String get taxGbStudentLoanPlan1 => 'Plan 1';

  @override
  String get taxGbStudentLoanPlan2 => 'Plan 2';

  @override
  String get taxGbStudentLoanPlan4 => 'Plan 4';

  @override
  String get taxGbStudentLoanPlan5 => 'Plan 5';

  @override
  String get taxGbStudentLoanPostgraduate => 'Postgraduate loan';

  @override
  String get taxUsFilingSingle => 'Single';

  @override
  String get taxUsFilingMarriedJointly => 'Married filing jointly';

  @override
  String get taxUsFilingMarriedSeparately => 'Married filing separately';

  @override
  String get taxUsFilingHeadOfHousehold => 'Head of household';

  @override
  String get taxUsFilingQualifyingSurvivingSpouse =>
      'Qualifying surviving spouse';

  @override
  String get taxUsHomeOfficeSimplified => 'Simplified (\$5 per square foot)';

  @override
  String get taxUsHomeOfficeRegular => 'Regular (Form 8829)';

  @override
  String get taxDeEinkunftsArtFreiberuflich =>
      'Freiberufler (liberal profession)';

  @override
  String get taxDeEinkunftsArtGewerblich => 'Gewerbetreibender (trade)';

  @override
  String get taxDeBundeslandBw => 'Baden-Württemberg';

  @override
  String get taxDeBundeslandBy => 'Bavaria';

  @override
  String get taxDeBundeslandBe => 'Berlin';

  @override
  String get taxDeBundeslandBb => 'Brandenburg';

  @override
  String get taxDeBundeslandHb => 'Bremen';

  @override
  String get taxDeBundeslandHh => 'Hamburg';

  @override
  String get taxDeBundeslandHe => 'Hesse';

  @override
  String get taxDeBundeslandMv => 'Mecklenburg-Vorpommern';

  @override
  String get taxDeBundeslandNi => 'Lower Saxony';

  @override
  String get taxDeBundeslandNw => 'North Rhine-Westphalia';

  @override
  String get taxDeBundeslandRp => 'Rhineland-Palatinate';

  @override
  String get taxDeBundeslandSl => 'Saarland';

  @override
  String get taxDeBundeslandSn => 'Saxony';

  @override
  String get taxDeBundeslandSt => 'Saxony-Anhalt';

  @override
  String get taxDeBundeslandSh => 'Schleswig-Holstein';

  @override
  String get taxDeBundeslandTh => 'Thuringia';

  @override
  String get taxProfileCountError => 'Enter a whole number of 0 or more.';

  @override
  String get taxProfileAmountError =>
      'Enter the amount as a number, such as 4800.';

  @override
  String get taxProfileAnswerUnanswered => 'Not answered';

  @override
  String get taxProfileAnswerYes => 'Yes';

  @override
  String get taxProfileAnswerNo => 'No';

  @override
  String get taxQCommonEntityKind => 'Entity kind';

  @override
  String get taxQCommonEntityKindIndividual => 'Individual';

  @override
  String get taxQCommonEntityKindSoleTrader => 'Sole trader';

  @override
  String get taxQCommonEntityKindCompany => 'Company';

  @override
  String get taxQCommonSalesTaxRegistered => 'Registered for sales tax or VAT';

  @override
  String get taxQCommonSalesTaxRegisteredHelp =>
      'Turn this on if you charge and reclaim sales tax on these books.';

  @override
  String get taxQCommonTaxResident => 'Tax resident of this country';

  @override
  String get taxQCommonTaxResidentHelp =>
      'Residence decides which rules apply to you. Tax-saving ideas wait until you answer this.';

  @override
  String get taxQCommonUsPerson => 'US person';

  @override
  String get taxQCommonUsPersonHelp =>
      'US citizens, green card holders and people who meet the substantial presence test owe US filings wherever they live.';

  @override
  String get taxQGbScottishTaxpayer => 'Scottish taxpayer';

  @override
  String get taxQGbScottishTaxpayerHelp => 'Use Scottish income tax rates.';

  @override
  String get taxQGbStudentLoanPlan => 'Student loan plan';

  @override
  String get taxQGbStudentLoanPlanPlan1 => 'Plan 1';

  @override
  String get taxQGbStudentLoanPlanPlan2 => 'Plan 2';

  @override
  String get taxQGbStudentLoanPlanPlan4 => 'Plan 4';

  @override
  String get taxQGbStudentLoanPlanPlan5 => 'Plan 5';

  @override
  String get taxQGbStudentLoanPlanNone => 'No student loan';

  @override
  String get taxQGbPostgraduateLoan => 'Postgraduate loan';

  @override
  String get taxQGbPostgraduateLoanHelp =>
      'Repay 6% of income above £21,000 on top of any undergraduate plan.';

  @override
  String get taxQGbAccountingPeriodEnd => 'Accounting period end';

  @override
  String get taxQGbAccountingPeriodEndHelp =>
      'The company\'s year end. Corporation Tax runs on these periods, not the tax year.';

  @override
  String get taxQGbAccountingPeriodMonth => 'Month';

  @override
  String get taxQGbAccountingPeriodDay => 'Day';

  @override
  String get taxQGbAssociatedCompanies => 'Associated companies';

  @override
  String get taxQGbAssociatedCompaniesHelp =>
      'Other companies under common control. Each one divides the £50,000 and £250,000 limits.';

  @override
  String get taxQUsFilingStatus => 'Filing status';

  @override
  String get taxQUsFilingStatusSingle => 'Single';

  @override
  String get taxQUsFilingStatusMarriedFilingJointly => 'Married filing jointly';

  @override
  String get taxQUsFilingStatusMarriedFilingSeparately =>
      'Married filing separately';

  @override
  String get taxQUsFilingStatusHeadOfHousehold => 'Head of household';

  @override
  String get taxQUsFilingStatusQualifyingSurvivingSpouse =>
      'Qualifying surviving spouse';

  @override
  String get taxQUsTaxpayerHasSsn => 'You have an SSN';

  @override
  String get taxQUsTaxpayerHasSsnHelp =>
      'Required for the tips, overtime, and senior deductions.';

  @override
  String get taxQUsSpouseHasSsn => 'Your spouse has an SSN';

  @override
  String get taxQUsSpouseHasSsnHelp =>
      'Required for the tips, overtime, and senior deductions.';

  @override
  String get taxQUsTaxpayer65OrOlder => 'You are 65 or older';

  @override
  String get taxQUsSpouse65OrOlder => 'Your spouse is 65 or older';

  @override
  String get taxQUsDependentsUnder17 => 'Dependents under 17';

  @override
  String get taxQUsDependentsUnder17Help =>
      'The number of people you claim as dependents.';

  @override
  String get taxQUsDependents17OrOlder => 'Dependents 17 or older';

  @override
  String get taxQUsDependents17OrOlderHelp =>
      'The number of people you claim as dependents.';

  @override
  String get taxQUsDependentsHaveSsn => 'All dependents have an SSN';

  @override
  String get taxQUsDependentsHaveSsnHelp =>
      'Only dependents with an SSN valid for employment earn a credit.';

  @override
  String get taxQUsForeignEarnedIncomeExclusion =>
      'Foreign earned income exclusion';

  @override
  String get taxQUsForeignEarnedIncomeExclusionHelp =>
      'The amount you excluded on Form 2555 this year. It is added back when the investment income and deduction phase-outs check your income.';

  @override
  String get taxQUsSpecifiedServiceTrade => 'Specified service business';

  @override
  String get taxQUsSpecifiedServiceTradeHelp =>
      'Consulting, law, health and similar businesses phase out of the qualified business income deduction.';

  @override
  String get taxQUsHomeOfficeMethod => 'Home office method';

  @override
  String get taxQUsHomeOfficeMethodSimplified =>
      'Simplified (\$5 per square foot)';

  @override
  String get taxQUsHomeOfficeMethodRegular => 'Regular (Form 8829)';

  @override
  String get taxQNgAnnualRent => 'Annual rent paid';

  @override
  String get taxQNgAnnualRentHelp =>
      'Used for rent relief under the Nigeria Tax Act.';

  @override
  String get taxQNgSmallCompanyCeiling => 'Small company turnover ceiling';

  @override
  String get taxQNgSmallCompanyCeilingHelp =>
      'The two Nigerian Acts disagree: the Nigeria Tax Act gazette says N50,000,000 and the Administration Act says N100,000,000. Pick the figure that should decide your company\'s small company status.';

  @override
  String get taxQNgSmallCompanyCeilingGazette =>
      'N50,000,000 (Nigeria Tax Act gazette)';

  @override
  String get taxQNgSmallCompanyCeilingIntended =>
      'N100,000,000 (Administration Act)';

  @override
  String get taxQNgMneGroupMember => 'Member of a multinational group';

  @override
  String get taxQNgMneGroupMemberHelp =>
      'Multinational group members may owe the 15% minimum effective tax rate whatever their turnover.';

  @override
  String get taxQDeJointAssessment => 'Joint assessment';

  @override
  String get taxQDeJointAssessmentHelp =>
      'Spouses assessed together with income splitting.';

  @override
  String get taxQDeSpouseEmployed => 'Spouse also earns wages';

  @override
  String get taxQDeSpouseEmployedHelp =>
      'Each employed spouse claims their own worker\'s flat-rate allowance and files their own Anlage N.';

  @override
  String get taxQDeChurchTax => 'Church tax';

  @override
  String get taxQDeChurchTaxHelp => 'Kirchensteuer on top of income tax.';

  @override
  String get taxQDeChurchState => 'State (Land) of the church tax';

  @override
  String get taxQDeChurchStateHelp =>
      'Sets the rate: 8% in Bavaria and Baden-Württemberg, 9% elsewhere. Leave it out to assume 9%.';

  @override
  String get taxQDeChurchStateBadenWuerttemberg => 'Baden-Württemberg';

  @override
  String get taxQDeChurchStateBayern => 'Bavaria';

  @override
  String get taxQDeChurchStateBerlin => 'Berlin';

  @override
  String get taxQDeChurchStateBrandenburg => 'Brandenburg';

  @override
  String get taxQDeChurchStateBremen => 'Bremen';

  @override
  String get taxQDeChurchStateHamburg => 'Hamburg';

  @override
  String get taxQDeChurchStateHessen => 'Hesse';

  @override
  String get taxQDeChurchStateMecklenburgVorpommern => 'Mecklenburg-Vorpommern';

  @override
  String get taxQDeChurchStateNiedersachsen => 'Lower Saxony';

  @override
  String get taxQDeChurchStateNordrheinWestfalen => 'North Rhine-Westphalia';

  @override
  String get taxQDeChurchStateRheinlandPfalz => 'Rhineland-Palatinate';

  @override
  String get taxQDeChurchStateSaarland => 'Saarland';

  @override
  String get taxQDeChurchStateSachsen => 'Saxony';

  @override
  String get taxQDeChurchStateSachsenAnhalt => 'Saxony-Anhalt';

  @override
  String get taxQDeChurchStateSchleswigHolstein => 'Schleswig-Holstein';

  @override
  String get taxQDeChurchStateThueringen => 'Thuringia';

  @override
  String get taxQDeChurchStateNone => 'Not specified (assume 9%)';

  @override
  String get taxQDeChildren => 'Children (Kindergeld)';

  @override
  String get taxQDeChildrenHelp =>
      'Children you receive Kindergeld for; a full twelve months per child is assumed.';

  @override
  String get taxQDeStatutoryPension => 'Statutory pension contributions';

  @override
  String get taxQDeStatutoryPensionHelp =>
      'Employee and employer share per year; they reduce the Rürup (Basisrente) deduction.';

  @override
  String get taxQDeCommuteKm => 'Commute: one-way distance (km)';

  @override
  String get taxQDeCommuteKmHelp =>
      'Full kilometres to your first workplace, shortest route (Anlage N).';

  @override
  String get taxQDeCommuteDays => 'Commute: days travelled';

  @override
  String get taxQDeCommuteDaysHelp =>
      'Days you actually visited the workplace; illness, holiday and home-office days do not count.';

  @override
  String get taxQDeSmallBusinessExemption => 'Small business VAT exemption';

  @override
  String get taxQDeSmallBusinessExemptionHelp =>
      'Kleinunternehmerregelung: no VAT charged or reclaimed.';

  @override
  String get taxQDeEinkunftsArt => 'Type of self-employment';

  @override
  String get taxQDeEinkunftsArtHelp =>
      'Freiberufler owe no trade tax and file Anlage S; Gewerbetreibende owe Gewerbesteuer and file Anlage G.';

  @override
  String get taxQDeEinkunftsArtFreiberuflich =>
      'Freiberufler (liberal profession)';

  @override
  String get taxQDeEinkunftsArtGewerblich => 'Gewerbetreibender (trade)';

  @override
  String get taxQDePriorTurnover => 'Previous year\'s turnover';

  @override
  String get taxQDePriorTurnoverHelp =>
      'Total turnover of last year; it decides the Kleinunternehmer test (at most €25,000 prior year, €100,000 this year).';

  @override
  String get taxLinkedBudget => 'Linked personal budget';

  @override
  String get taxLinkedBudgetHint => 'The personal budget this business feeds.';

  @override
  String get taxLinkedBudgetNone => 'None';

  @override
  String get taxLinkedBudgetError => 'Choose a different budget to link.';

  @override
  String get taxCategorySheetTitle => 'Tax category';

  @override
  String get taxCategorySheetSearch => 'Search categories';

  @override
  String get taxCategoryNone => 'None';

  @override
  String get taxCategoryNoneHint => 'Leave this out of the tax report.';

  @override
  String get taxCategoryKindIncome => 'Income';

  @override
  String get taxCategoryKindExpense => 'Expenses';

  @override
  String get taxCategoryKindDisposalProceeds => 'Disposal proceeds';

  @override
  String get taxCategoryKindDisposalCost => 'Acquisition costs';

  @override
  String get taxCategoryKindRelief => 'Reliefs';

  @override
  String get taxCategoryKindTaxPaid => 'Tax already paid';

  @override
  String get taxCategoryKindSalesTaxCollected => 'Sales tax collected';

  @override
  String get taxCategoryKindSalesTaxPaid => 'Sales tax paid';

  @override
  String get taxCategoryKindOutOfScope => 'Outside tax';

  @override
  String taxCategorySearchEmpty(String query) {
    return 'No categories match \"$query\".';
  }

  @override
  String get taxCategorySheetSave => 'Save category';

  @override
  String get taxCategorySheetSaved => 'Tax category updated.';

  @override
  String get taxCategorySheetError => 'We couldn\'t update the tax category.';

  @override
  String get taxCategorySheetEmpty =>
      'Set up a tax profile first to choose a category.';

  @override
  String get taxCategorySheetSetupAction => 'Set up taxes';

  @override
  String get taxCategorySheetLoading => 'Loading tax categories';

  @override
  String get taxCategorySheetLoadError => 'We couldn\'t load tax categories.';

  @override
  String get taxCategoryRowLabel => 'Tax category';

  @override
  String get taxCategoryNotSet => 'Not set';

  @override
  String get taxCategoryTagged => 'Tagged';

  @override
  String get taxTransactionBusinessUse => 'Business use';

  @override
  String taxTransactionBusinessUseValue(int percent) {
    return '$percent%';
  }

  @override
  String get taxTransactionSalesTax => 'Sales tax included';

  @override
  String get taxTransactionSalesTaxHint =>
      'The tax already inside the transaction amount.';

  @override
  String get taxTransactionSalesTaxError =>
      'Enter an amount no larger than the transaction.';

  @override
  String get taxCategoryLoadRetry => 'Try again';

  @override
  String get assistantApply => 'Apply';

  @override
  String assistantCitationSemantics(int number, String title) {
    return 'Source $number: $title';
  }

  @override
  String get assistantComposerHint => 'Ask about money, tax or crypto…';

  @override
  String get assistantConversationDelete => 'Delete conversation';

  @override
  String get assistantConversationDeleteError =>
      'Could not delete the conversation.';

  @override
  String get assistantConversationDeleteMessage =>
      'The chat and its messages are removed. Proposals it made stay in your plan.';

  @override
  String get assistantConversationDeleteTitle => 'Delete this conversation?';

  @override
  String get assistantConversationDeletedToast => 'Conversation deleted';

  @override
  String get assistantConversationListEmpty =>
      'No conversations yet. Your first question starts one.';

  @override
  String get assistantConversations => 'Conversations';

  @override
  String assistantConversationsLeft(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'About $count conversations left this month',
      one: 'About 1 conversation left this month',
      zero: 'No full conversations left this month',
    );
    return '$_temp0';
  }

  @override
  String get assistantConversationsLoadError => 'Could not load conversations.';

  @override
  String get assistantDisclaimer => 'Guidance, not regulated financial advice.';

  @override
  String get assistantDismiss => 'Dismiss';

  @override
  String get assistantEmptyMessage =>
      'Ask about your plan, your taxes or your crypto. I show what the rules say and what your figures show, with sources. You decide what to do, and I never change anything on my own.';

  @override
  String get assistantEmptyTitle => 'Ask the Money guide';

  @override
  String get assistantErrorAllowanceMessage =>
      'You\'ve used this month\'s included Money guide usage. It resets with your next billing period, or you can connect your own provider and keep going now.';

  @override
  String get assistantErrorAllowanceTitle => 'Included usage is spent';

  @override
  String get assistantErrorEntitlementMessage =>
      'The Money guide is part of OpenBudget Plus. Subscribe to keep asking, or connect your own OpenAI-compatible provider.';

  @override
  String get assistantErrorEntitlementTitle => 'OpenBudget Plus is needed';

  @override
  String get assistantErrorGetPlus => 'Get OpenBudget Plus';

  @override
  String get assistantErrorNetworkMessage =>
      'Check your connection and try again.';

  @override
  String get assistantErrorNetworkTitle => 'Couldn\'t reach the Money guide';

  @override
  String get assistantErrorProviderMessage =>
      'The built-in provider isn\'t available. Try again, or connect your own OpenAI-compatible provider.';

  @override
  String get assistantErrorProviderTitle =>
      'The Money guide has no provider right now';

  @override
  String get assistantErrorTryAgain => 'Try again';

  @override
  String get assistantErrorUnknownMessage =>
      'Something went wrong while answering. Try again.';

  @override
  String get assistantErrorUnknownTitle => 'The Money guide couldn\'t finish';

  @override
  String get assistantErrorUseOwnProvider => 'Use your own provider';

  @override
  String get assistantErrorValidationTitle => 'That request wasn\'t valid';

  @override
  String get assistantLoadingHistory => 'Opening the conversation…';

  @override
  String get assistantNewConversation => 'New conversation';

  @override
  String get assistantOpenProposals => 'Review proposals';

  @override
  String get assistantOwnProviderUsage => 'Using your own provider';

  @override
  String get assistantOwnProviderUsageHint =>
      'Calls go to your provider and never count against the included usage.';

  @override
  String assistantPendingProposals(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count proposals waiting',
      one: '1 proposal waiting',
    );
    return '$_temp0';
  }

  @override
  String get assistantProposalActionError =>
      'Could not update that proposal. Try again.';

  @override
  String get assistantProposalApplied => 'Applied';

  @override
  String get assistantProposalAppliedToast => 'Proposal applied';

  @override
  String get assistantProposalDismissed => 'Dismissed';

  @override
  String get assistantProposalDismissedToast => 'Proposal dismissed';

  @override
  String get assistantProposalEnvelopeTax => 'Envelope tax category';

  @override
  String get assistantProposalMoveMoney => 'Move money';

  @override
  String get assistantProposalPendingLabel => 'Waiting for your call';

  @override
  String get assistantProposalRememberPreference => 'Remember what matters';

  @override
  String get assistantProposalSetGoal => 'Set a goal';

  @override
  String get assistantProposalTransactionTax => 'Transaction tax category';

  @override
  String get assistantProposalsEmptyMessage =>
      'When the Money guide suggests a move, it waits here for you to apply or dismiss it.';

  @override
  String get assistantProposalsEmptyTitle => 'Nothing waiting';

  @override
  String get assistantProposalsHistorySection => 'Past proposals';

  @override
  String get assistantProposalsLoadError => 'Could not load proposals.';

  @override
  String get assistantProposalsLoading => 'Gathering proposals…';

  @override
  String get assistantProposalsPendingSection => 'Waiting for you';

  @override
  String get assistantProposalsTitle => 'Money guide suggestions';

  @override
  String get assistantProviderApiKey => 'API key';

  @override
  String get assistantProviderApiKeyHint => 'sk-…';

  @override
  String get assistantProviderBaseUrl => 'Base URL';

  @override
  String get assistantProviderBaseUrlHint => 'https://api.example.com/v1';

  @override
  String get assistantProviderEnterKeyAgain =>
      'Saved keys are never shown. Enter the key again to save changes.';

  @override
  String get assistantProviderIntro =>
      'Connect an OpenAI-compatible provider to use the Money guide with your own key.';

  @override
  String get assistantProviderKeyRequired => 'Enter the API key.';

  @override
  String assistantProviderKeyStored(String hint) {
    return '••••$hint';
  }

  @override
  String get assistantProviderLoadError =>
      'Could not load your provider settings.';

  @override
  String get assistantProviderLoading => 'Loading provider settings…';

  @override
  String get assistantProviderModel => 'Model';

  @override
  String get assistantProviderModelHint => 'model-name';

  @override
  String get assistantProviderModelRequired => 'Enter the model name.';

  @override
  String get assistantProviderPrivacy =>
      'The key is stored encrypted on our servers and is only used to call the provider you name here.';

  @override
  String get assistantProviderRemove => 'Remove provider';

  @override
  String get assistantProviderRemovedToast => 'Provider removed';

  @override
  String get assistantProviderRemoveError => 'Could not remove the provider.';

  @override
  String get assistantProviderRemoveMessage =>
      'The Money guide will go back to the included provider, which needs OpenBudget Plus.';

  @override
  String get assistantProviderRemoveTitle => 'Remove this provider?';

  @override
  String get assistantProviderReplace => 'Use a different provider';

  @override
  String get assistantProviderSave => 'Save provider';

  @override
  String get assistantProviderSavedTitle => 'Your provider is connected';

  @override
  String get assistantProviderSavedToast => 'Provider saved';

  @override
  String get assistantProviderSaveError => 'Could not save the provider.';

  @override
  String get assistantProviderSettingsHint =>
      'Use your own OpenAI-compatible provider';

  @override
  String get assistantProviderSettingsRow => 'Money guide provider';

  @override
  String get assistantProviderTitle => 'Money guide provider';

  @override
  String get assistantProviderUrlInvalid =>
      'Use a full HTTPS URL that points at the provider.';

  @override
  String get assistantProviderUrlRequired =>
      'Enter the provider\'s HTTPS base URL.';

  @override
  String get assistantReplyDisclaimerDe =>
      'General information, not tax advice for your individual case. Rules change. For your situation, ask a Steuerberater or a Lohnsteuerhilfeverein.';

  @override
  String get assistantReplyDisclaimerGb =>
      'Information only, not tax, legal or investment advice, and it doesn\'t recommend any investment, pension or ISA product. Rules change, so check with a qualified professional.';

  @override
  String get assistantReplyDisclaimerGeneric =>
      'Information only, not tax, legal or investment advice. Rules change, so check with a qualified professional before you act on it.';

  @override
  String get assistantReplyDisclaimerNg =>
      'Information only, not tax, legal or investment advice. Rules change, so confirm with a registered tax practitioner and the tax authority before relying on this.';

  @override
  String get assistantReplyDisclaimerUs =>
      'Information only, not tax, legal or investment advice. A general educational calculation, not a written federal tax opinion. Rules change, so check with a qualified professional.';

  @override
  String get assistantRetry => 'Try again';

  @override
  String get assistantSend => 'Send message';

  @override
  String get assistantSourceAnnouncedBadge => 'Announced, not yet law';

  @override
  String assistantSourceChecked(String date) {
    return 'Checked $date';
  }

  @override
  String assistantSourceNumber(int number) {
    return 'Source $number';
  }

  @override
  String assistantSourceOpen(String authority) {
    return 'Open $authority';
  }

  @override
  String assistantSourceOpenSemantics(String title) {
    return 'Open source: $title';
  }

  @override
  String assistantSourcesButton(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count sources',
      one: '1 source',
    );
    return '$_temp0';
  }

  @override
  String get assistantSourcesIntro =>
      'Where the rules and figures in this answer come from. Open one to read it at the source.';

  @override
  String get assistantSourcesTitle => 'Sources';

  @override
  String get assistantSuggestionCuts => 'Where can I cut spending?';

  @override
  String get assistantSuggestionGoals => 'Am I on track for my goals?';

  @override
  String get assistantSuggestionTax => 'How much tax will I owe this year?';

  @override
  String get assistantTitle => 'Money guide';

  @override
  String get assistantToolGetNetWorth => 'Looked at your net worth';

  @override
  String get assistantToolGetSpendingSummary => 'Looked at your spending';

  @override
  String get assistantToolGetTaxCalendar => 'Checked your tax deadlines';

  @override
  String get assistantToolGetTaxReport => 'Looked at your tax report';

  @override
  String get assistantToolGetTaxSummary => 'Looked at your tax summary';

  @override
  String get assistantToolListEntities => 'Looked at your budgets';

  @override
  String get assistantToolListEnvelopes => 'Looked at your envelopes';

  @override
  String get assistantToolListTaxCategories => 'Looked at tax categories';

  @override
  String get assistantToolProposeEnvelopeTax =>
      'Drafted an envelope tax change';

  @override
  String get assistantToolProposeMoveMoney => 'Drafted a money move';

  @override
  String get assistantToolProposeTransactionTax =>
      'Drafted a tax category change';

  @override
  String get assistantToolSearchKnowledge => 'Checked the sourced rules';

  @override
  String get assistantToolSearchTransactions => 'Searched your transactions';

  @override
  String get assistantToolUnknown => 'Looked something up';

  @override
  String get assistantTyping => 'The Money guide is thinking…';

  @override
  String get assistantUntitledConversation => 'Untitled conversation';

  @override
  String get assistantUsageLoading => 'Checking this month\'s usage…';

  @override
  String get assistantUsageUnavailable => 'Usage isn\'t available right now.';

  @override
  String assistantUsageZen(String used, String allowance) {
    return '$used of $allowance used this month';
  }

  @override
  String get plusTitle => 'OpenBudget Plus';

  @override
  String get plusNavSubtitle => 'Tax reports, the Money guide and more';

  @override
  String get plusHeroHeadline => 'Get more from every envelope';

  @override
  String get plusHeroBody =>
      'Tax reports, a Money guide that knows your budget, and room to bring your own agent.';

  @override
  String get plusPriceAmount => '\$20';

  @override
  String get plusPricePeriod => 'a month';

  @override
  String get plusPriceNote => 'Cancel whenever you like.';

  @override
  String get plusIncludedUsage =>
      '\$5 of Money guide usage included every month';

  @override
  String get plusBenefitsTitle => 'What you get';

  @override
  String get plusBenefitTaxTitle => 'Tax reports';

  @override
  String get plusBenefitTaxBody =>
      'UK, US, Nigeria and Germany, built from your own transactions.';

  @override
  String get plusBenefitAssistantTitle => 'The Money guide';

  @override
  String get plusBenefitAssistantBody =>
      'Ask questions about your money, with \$5 of usage included each month.';

  @override
  String get plusBenefitAgentTitle => 'Bring your own agent';

  @override
  String get plusBenefitAgentBody =>
      'Connect an OpenAI-compatible provider and use your own key.';

  @override
  String get plusChooseRail => 'Choose how to pay';

  @override
  String get plusStripeButton => 'Pay with card';

  @override
  String get plusStripeNote => 'Secure checkout opens in your browser.';

  @override
  String get plusSolanaButton => 'Pay with USDC';

  @override
  String get plusSolanaNote => 'Subscribe from a Solana wallet on this device.';

  @override
  String get plusStoreAppleButton => 'Subscribe in the App Store';

  @override
  String get plusStoreGoogleButton => 'Subscribe on Google Play';

  @override
  String get plusStoreUnavailable =>
      'Store purchases are unavailable in this build.';

  @override
  String get plusStoreHint =>
      'Billed through your store account. Cancel any time in your store settings.';

  @override
  String get plusRestorePurchases => 'Restore purchases';

  @override
  String get plusRestoreSuccess => 'Purchases restored.';

  @override
  String get plusPurchaseSuccess =>
      'Purchase complete. Your plan will update in a moment.';

  @override
  String get plusRefreshButton => 'I\'ve paid, refresh';

  @override
  String get plusRefreshNote =>
      'After checkout, come back and check your plan.';

  @override
  String get plusPlanTitle => 'Your OpenBudget Plus plan';

  @override
  String plusSource(String source) {
    return 'Paid with $source';
  }

  @override
  String get plusSourceStripe => 'Card';

  @override
  String get plusSourceAppStore => 'App Store';

  @override
  String get plusSourcePlayStore => 'Google Play';

  @override
  String get plusSourceSolana => 'Solana';

  @override
  String get plusStatusActive => 'Active';

  @override
  String get plusStatusPastDue => 'Past due';

  @override
  String get plusStatusCanceled => 'Cancelled';

  @override
  String get plusStatusExpired => 'Expired';

  @override
  String plusRenewsOn(String date) {
    return 'Renews on $date';
  }

  @override
  String plusEndsOn(String date) {
    return 'Ends on $date';
  }

  @override
  String plusEndedOn(String date) {
    return 'Ended on $date';
  }

  @override
  String get plusManage => 'Manage';

  @override
  String get plusManageSolanaBody =>
      'Cancel from the wallet that approved this subscription. OpenBudget stops charging when the on-chain subscription ends.';

  @override
  String get plusLoading => 'Loading your plan…';

  @override
  String get plusLoadError => 'Could not load your plan';

  @override
  String get plusLoadErrorBody => 'Check your connection, then try again.';

  @override
  String get plusRetry => 'Try again';

  @override
  String get plusCheckoutSuccess => 'Payment received. Checking your plan…';

  @override
  String get plusCheckoutCancelled =>
      'Checkout cancelled. Nothing was charged.';

  @override
  String get plusFailureCancelled => 'Nothing was charged.';

  @override
  String get plusFailureRejected => 'The wallet request was cancelled.';

  @override
  String get plusFailureUnavailable =>
      'That payment method is not available right now.';

  @override
  String get plusFailureFailed => 'That did not work. Try again.';

  @override
  String get plusPriceCurrencyNote =>
      'OpenBudget Plus is billed in US dollars.';

  @override
  String get agentAccessTitle => 'Agent access';

  @override
  String get agentAccessSettingsSubtitle =>
      'Connect Claude Code or another MCP client';

  @override
  String get agentAccessIntro =>
      'Personal access tokens let external agents such as Claude Code and Codex read your budgets and tax reports over MCP.';

  @override
  String get agentAccessTokenName => 'Token name';

  @override
  String get agentAccessTokenNameHint => 'Claude Code';

  @override
  String get agentAccessNameRequired => 'Enter a name for this token.';

  @override
  String get agentAccessCanPropose => 'Can propose changes';

  @override
  String get agentAccessCanProposeHint =>
      'The agent can suggest budget and tax changes. You still apply or dismiss them in OpenBudget.';

  @override
  String get agentAccessCreate => 'Create token';

  @override
  String get agentAccessCreating => 'Creating token…';

  @override
  String get agentAccessTokensSection => 'Your tokens';

  @override
  String get agentAccessEmptyTitle => 'No agent tokens yet';

  @override
  String get agentAccessEmptyBody =>
      'Create a token above, then point your MCP client at the server.';

  @override
  String agentAccessTokenPrefix(String prefix) {
    return '$prefix…';
  }

  @override
  String agentAccessCreated(String date) {
    return 'Created $date';
  }

  @override
  String agentAccessLastUsed(String date) {
    return 'Last used $date';
  }

  @override
  String get agentAccessNeverUsed => 'Never used';

  @override
  String get agentAccessRevoked => 'Revoked';

  @override
  String get agentAccessRevoke => 'Revoke';

  @override
  String get agentAccessRevoking => 'Revoking…';

  @override
  String get agentAccessRevokeTitle => 'Revoke this token?';

  @override
  String get agentAccessRevokeMessage =>
      'Any agent using this token stops working immediately. This cannot be undone.';

  @override
  String get agentAccessRevokeConfirm => 'Revoke token';

  @override
  String get agentAccessRevokedToast => 'Token revoked.';

  @override
  String get agentAccessTokenDialogTitle => 'Your new token';

  @override
  String get agentAccessTokenDialogWarning =>
      'Copy this token now. It is shown once and cannot be recovered; the server stores only its hash.';

  @override
  String get agentAccessCopyToken => 'Copy token';

  @override
  String get agentAccessCopiedToast => 'Token copied to clipboard.';

  @override
  String get agentAccessFailure => 'That did not work. Try again.';

  @override
  String get agentAccessLoading => 'Loading your agent tokens…';

  @override
  String get agentAccessLoadError => 'Could not load your agent tokens';

  @override
  String get agentAccessLoadErrorBody =>
      'Check your connection, then try again.';

  @override
  String get agentAccessRetry => 'Try again';

  @override
  String get agentAccessSetupTitle => 'Connect a client';

  @override
  String get agentAccessSetupBody =>
      'Point your MCP client at the server\'s /mcp route and send the token as a Bearer token. Agents never change your money directly: they propose changes, and you apply or dismiss them in OpenBudget.';

  @override
  String get agentAccessSetupExample => 'Authorization: Bearer obk_…';

  @override
  String get whatsNewTitle => 'What\'s new';

  @override
  String whatsNewVersion(String version) {
    return 'Version $version';
  }

  @override
  String get whatsNewGotIt => 'Got it';

  @override
  String get whatsNewSettingHint => 'See what changed in this update';

  @override
  String get whatsNewEmptyTitle => 'Nothing new to read';

  @override
  String get whatsNewEmptyMessage =>
      'This version does not have release notes. You\'re all caught up.';

  @override
  String get whatsNewErrorTitle => 'We couldn\'t read these notes';

  @override
  String get whatsNewErrorMessage =>
      'The release notes for this version aren\'t in a format OpenBudget can show.';

  @override
  String get booksEntryTitle => 'Books';

  @override
  String get booksEntryEnableTitle => 'Enable double-entry books';

  @override
  String get booksEnableDialogTitle => 'Enable double-entry books?';

  @override
  String booksEnableDialogBody(String budget) {
    return 'Books add double-entry accounting to $budget: a chart of accounts, journals and a trial balance. Envelopes keep working as they do today. The switch is one-way — once books are on for this budget, they cannot be turned back off.';
  }

  @override
  String get booksEnableDialogConfirm => 'Enable books';

  @override
  String get booksEnabledToast => 'Double-entry books are on';

  @override
  String get booksEnableError => 'We couldn\'t enable books. Try again.';

  @override
  String get booksTitle => 'Books';

  @override
  String get booksTabJournals => 'Journals';

  @override
  String get booksTabAccounts => 'Accounts';

  @override
  String get booksTabTrialBalance => 'Trial balance';

  @override
  String get booksLockDateLabel => 'Lock date';

  @override
  String get booksLockDateNone => 'No lock date set';

  @override
  String get booksLockDateAction => 'Set lock date';

  @override
  String get booksLockDateHint =>
      'Posting and reversing on or before this date is blocked.';

  @override
  String booksLockDateSavedToast(String date) {
    return 'Books locked through $date';
  }

  @override
  String get booksLockDateError => 'We couldn\'t set the lock date. Try again.';

  @override
  String get booksJournalsLoadError => 'We couldn\'t load your journals.';

  @override
  String get booksAccountsLoadError =>
      'We couldn\'t load your chart of accounts.';

  @override
  String get booksTrialBalanceLoadError =>
      'We couldn\'t load the trial balance.';

  @override
  String get booksNewJournalTooltip => 'New journal';

  @override
  String get booksJournalEmptyTitle => 'No journals yet';

  @override
  String get booksJournalEmptyMessage =>
      'Post your first journal to start the books.';

  @override
  String get booksJournalEmptyAction => 'New journal';

  @override
  String get booksAccountsEmptyTitle => 'No accounts yet';

  @override
  String get booksAccountsEmptyMessage =>
      'Your chart of accounts is seeded when books are enabled.';

  @override
  String get ledgerStatusDraft => 'Draft';

  @override
  String get ledgerStatusPosted => 'Posted';

  @override
  String get ledgerStatusReversed => 'Reversed';

  @override
  String get ledgerAccountTypeAsset => 'Assets';

  @override
  String get ledgerAccountTypeLiability => 'Liabilities';

  @override
  String get ledgerAccountTypeEquity => 'Equity';

  @override
  String get ledgerAccountTypeIncome => 'Income';

  @override
  String get ledgerAccountTypeExpense => 'Expenses';

  @override
  String get ledgerAccountArchived => 'Archived';

  @override
  String get ledgerTrialBalanceBalanced => 'Balanced';

  @override
  String ledgerTrialBalanceUnbalanced(String difference) {
    return 'Out of balance by $difference';
  }

  @override
  String get ledgerTrialBalanceEmpty =>
      'No posted movement through this date yet.';

  @override
  String get ledgerColumnDebit => 'Debit';

  @override
  String get ledgerColumnCredit => 'Credit';

  @override
  String get ledgerTotalsLabel => 'Totals';

  @override
  String get ledgerTrialBalanceAsOfLabel => 'As of';

  @override
  String get ledgerRetry => 'Try again';

  @override
  String get journalNewTitle => 'New journal';

  @override
  String get journalDetailTitle => 'Journal';

  @override
  String get journalDateLabel => 'Date';

  @override
  String get journalReferenceLabel => 'Reference';

  @override
  String get journalNarrationLabel => 'Narration';

  @override
  String get journalLineAccountLabel => 'Account';

  @override
  String get journalLinePickAccount => 'Choose an account';

  @override
  String get journalLineSideDebit => 'Debit';

  @override
  String get journalLineSideCredit => 'Credit';

  @override
  String get journalLineAmountLabel => 'Amount';

  @override
  String get journalAddLine => 'Add line';

  @override
  String get journalRemoveLineTooltip => 'Remove line';

  @override
  String get journalDebitsLabel => 'Debits';

  @override
  String get journalCreditsLabel => 'Credits';

  @override
  String get journalDifferenceLabel => 'Difference';

  @override
  String get journalBalancedLabel => 'Balanced';

  @override
  String journalUnbalancedLabel(String difference) {
    return 'Out of balance by $difference';
  }

  @override
  String get journalIssueAtLeastTwoLines =>
      'A journal needs at least two lines.';

  @override
  String journalIssueLineOneSideRequired(int index) {
    return 'Line $index needs a positive amount on one side.';
  }

  @override
  String get journalIssueUnbalancedFunctional =>
      'Debits and credits do not match yet.';

  @override
  String get journalIssueFallback => 'This journal is not ready to save.';

  @override
  String get journalAmountInvalid => 'Enter a valid amount';

  @override
  String get journalSaveDraft => 'Save draft';

  @override
  String get journalDraftSavedToast => 'Draft saved';

  @override
  String get journalPost => 'Post';

  @override
  String get journalPostConfirmTitle => 'Post this journal?';

  @override
  String get journalPostConfirmBody =>
      'Posting makes the journal permanent: posted journals cannot be edited or deleted. Mistakes are fixed by posting a reversal.';

  @override
  String get journalPostConfirmAction => 'Post journal';

  @override
  String get journalPostedToast => 'Journal posted';

  @override
  String get journalPostError => 'We couldn\'t post this journal. Try again.';

  @override
  String get journalSaveError => 'We couldn\'t save this draft. Try again.';

  @override
  String get journalDeleteTitle => 'Delete this draft?';

  @override
  String get journalDeleteBody =>
      'The draft and its lines will be removed. This cannot be undone.';

  @override
  String get journalDeleteAction => 'Delete draft';

  @override
  String get journalDeletedToast => 'Draft deleted';

  @override
  String get journalDeleteError => 'We couldn\'t delete this draft. Try again.';

  @override
  String get journalReadOnlyBanner =>
      'Posted journals cannot be edited. Fix mistakes with a reversal.';

  @override
  String get journalReverse => 'Reverse';

  @override
  String get journalReverseConfirmTitle => 'Reverse this journal?';

  @override
  String get journalReverseConfirmBody =>
      'A mirror journal will undo this one on the date you choose. The original stays in the books, marked reversed.';

  @override
  String get journalReverseDateLabel => 'Reversal date';

  @override
  String get journalReverseAction => 'Reverse journal';

  @override
  String get journalReversedToast => 'Journal reversed';

  @override
  String get journalReverseError =>
      'We couldn\'t reverse this journal. Try again.';

  @override
  String journalReversalOfLabel(String reference) {
    return 'Reversal of $reference';
  }

  @override
  String journalPostedAtLabel(String date) {
    return 'Posted $date';
  }

  @override
  String get journalEditTitle => 'Edit draft';

  @override
  String get journalEditAction => 'Edit draft';

  @override
  String get journalLinesHeader => 'Lines';

  @override
  String get journalLinesLoadError =>
      'We couldn\'t load this journal\'s lines. Try again.';

  @override
  String get createEntityTitle => 'Create your books';

  @override
  String get createEntityKindLabel => 'What are these books for?';

  @override
  String get entityKindPersonal => 'Personal';

  @override
  String get entityKindSoleTrader => 'Sole trader';

  @override
  String get entityKindCompany => 'Company';

  @override
  String get createEntityCountry => 'Country';

  @override
  String get createEntityTimeZone => 'Time zone';

  @override
  String get createEntityFiscalYearEnd => 'Financial year ends';

  @override
  String createEntityFiscalYearValue(int day, int month) {
    return 'Day $day of month $month';
  }

  @override
  String get createEntityTaxYear => 'Tax year';

  @override
  String createEntityTaxYearValue(String start, String end) {
    return '$start to $end';
  }

  @override
  String get createEntityPickCountry => 'Choose a country';

  @override
  String get createEntityPickCurrency => 'Choose a currency';

  @override
  String get createEntityPickTimeZone => 'Choose a time zone';

  @override
  String get createEntitySearchCountries => 'Search countries or codes';

  @override
  String get createEntitySearchCurrencies => 'Search currencies or codes';

  @override
  String get createEntitySearchTimeZones => 'Search time zones';

  @override
  String get createEntityClearSearch => 'Clear search';

  @override
  String get createEntityPickerSelected => 'Selected';

  @override
  String createEntityResultCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count results',
      one: '1 result',
    );
    return '$_temp0';
  }

  @override
  String createEntityNoMatch(String query) {
    return 'Nothing matches “$query”';
  }

  @override
  String get createEntitySectionTaxRules => 'With tax rules built in';

  @override
  String get createEntitySectionAllCountries => 'All countries';

  @override
  String createEntitySectionCountryCurrencies(String country) {
    return 'Used in $country';
  }

  @override
  String get createEntitySectionAllCurrencies => 'All currencies';

  @override
  String get entityDeleteNameField => 'Type the entity\'s name to confirm';

  @override
  String homeBudgetNetWorthShort(String amount) {
    return 'Net worth $amount';
  }

  @override
  String homeBudgetUncategorised(int count) {
    return '$count uncategorized';
  }

  @override
  String homeBudgetDueRecurring(int count) {
    return '$count recurring due';
  }

  @override
  String homeBudgetPendingProposals(int count) {
    return '$count proposals';
  }

  @override
  String netWorthAssetsLabel(String amount) {
    return 'Assets $amount';
  }

  @override
  String netWorthLiabilitiesLabel(String amount) {
    return 'Liabilities $amount';
  }

  @override
  String netWorthMissingCurrencies(String currencies) {
    return 'Not included: no rate for $currencies';
  }

  @override
  String netWorthRatesFrom(String date) {
    return 'Rates as of $date';
  }

  @override
  String get netWorthIncompleteTitle => 'Some accounts are not included';

  @override
  String netWorthIncompleteLine(int count, String currency) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count accounts',
      one: '1 account',
    );
    return 'Not included: $_temp0 in $currency (no rate)';
  }

  @override
  String get netWorthTabByEntity => 'By entity';

  @override
  String get netWorthTabByCurrency => 'By currency';

  @override
  String get netWorthTabByAccount => 'By account';

  @override
  String get cryptoBreakdownTitle => 'Crypto';

  @override
  String get cryptoBreakdownByChain => 'By chain';

  @override
  String get cryptoBreakdownByAsset => 'By asset';

  @override
  String cryptoBreakdownWallets(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Across $count wallets',
      one: 'Across 1 wallet',
    );
    return '$_temp0';
  }

  @override
  String cryptoBreakdownBarLabel(String grouping, String shares) {
    return '$grouping: $shares';
  }

  @override
  String cryptoBreakdownBarShare(String name, String share) {
    return '$name $share';
  }

  @override
  String get cryptoBreakdownShareUnderOne => '<1%';

  @override
  String get cryptoBreakdownOther => 'Other';

  @override
  String cryptoBreakdownOtherHoldings(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count smaller holdings',
      one: '1 smaller holding',
    );
    return '$_temp0';
  }

  @override
  String cryptoBreakdownChainHoldings(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count holdings',
      one: '1 holding',
    );
    return '$_temp0';
  }

  @override
  String cryptoBreakdownNetworksMore(String names, int count) {
    return '$names +$count';
  }

  @override
  String get cryptoBreakdownEmpty =>
      'Nothing is counted yet. Tokens without a price are left out until one is found.';

  @override
  String get cryptoBreakdownFootnote =>
      'Tokens that look like scams and tokens without a price are left out.';

  @override
  String cryptoBreakdownMissingRates(String currencies) {
    return 'No exchange rate for $currencies, so those holdings are left out of this figure.';
  }

  @override
  String get cryptoBreakdownLoadError => 'Couldn\'t load your crypto breakdown';

  @override
  String netWorthValuedOn(String date) {
    return 'Valued $date';
  }

  @override
  String netWorthRateLine(String native, String rate, String reporting) {
    return '1 $native = $rate $reporting';
  }

  @override
  String get netWorthIncompletePoint => 'Point based on incomplete data';

  @override
  String get netWorthHistory3M => '3M';

  @override
  String get netWorthHistory1Y => '1Y';

  @override
  String get netWorthHistoryAll => 'All';

  @override
  String netWorthAccountsCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count accounts',
      one: '1 account',
    );
    return '$_temp0';
  }

  @override
  String get entityCountInNetWorth => 'Count in my net worth';

  @override
  String get entityCountInNetWorthHint =>
      'Include this entity\'s accounts in your combined net worth.';

  @override
  String get settingsReportingCurrency => 'Reporting currency';

  @override
  String get addAccountCurrencyQuestion => 'What currency is this account in?';

  @override
  String get addAccountSelectCurrencyPlaceholder => 'Pick a currency';

  @override
  String get addAccountOnBudgetQuestion =>
      'Budget this account together with the plan';

  @override
  String get addAccountOnBudgetHint =>
      'On-budget accounts feed Ready to Assign.';

  @override
  String get addAccountTrackByQuestion => 'How should this account be tracked?';

  @override
  String get addAccountTrackByTransactions => 'By transactions';

  @override
  String get addAccountTrackByValue => 'By value';

  @override
  String get addAccountOpeningToday => 'Opening balance is from today';

  @override
  String get addAccountTypeProperty => 'Property';

  @override
  String get addAccountTypeVehicle => 'Vehicle';

  @override
  String get addAccountTypeOtherAsset => 'Other asset';

  @override
  String get accountGroupAssets => 'Assets';

  @override
  String get accountGroupLiabilities => 'Liabilities';

  @override
  String accountBaseEquivalent(String amount) {
    return '≈ $amount in base currency';
  }

  @override
  String get accountsConnectionsTitle => 'Bank connections';

  @override
  String get accountsConnectionPending => 'Syncing…';

  @override
  String get accountsConnectionSynced => 'Up to date';

  @override
  String get accountsConnectionFailed => 'Sync failed';

  @override
  String get accountsConnectionRemove => 'Remove';

  @override
  String get accountsConnectionRemoveTitle => 'Remove this connection?';

  @override
  String get accountsConnectionRemoveMessage =>
      'The bank link is removed. Accounts keep their history.';

  @override
  String transactionTransferPeer(String accountName) {
    return 'to $accountName';
  }

  @override
  String transactionBaseAmount(String amount) {
    return '$amount in base currency';
  }

  @override
  String get accountDetailReconcile => 'Reconcile';

  @override
  String accountDetailReportedBalance(String amount) {
    return 'Bank says $amount';
  }

  @override
  String accountDetailClearedLabel(String amount) {
    return 'Cleared $amount';
  }

  @override
  String accountDetailUnclearedLabel(String amount) {
    return 'Uncleared $amount';
  }

  @override
  String get accountDetailValuationsTitle => 'Value history';

  @override
  String get accountDetailUpdateValue => 'Update value';

  @override
  String accountDetailValuedOn(String date) {
    return 'Valued $date';
  }

  @override
  String get accountDetailHoldingsTitle => 'Holdings';

  @override
  String accountHoldingsValueLabel(String amount) {
    return 'Value $amount';
  }

  @override
  String accountHoldingsCostLabel(String amount) {
    return 'Cost $amount';
  }

  @override
  String accountHoldingsPnlLabel(String amount) {
    return 'P&L $amount';
  }

  @override
  String accountHoldingsQuantityLabel(String quantity) {
    return 'Quantity $quantity';
  }

  @override
  String accountReconcileTitle(String accountName) {
    return 'Reconcile $accountName';
  }

  @override
  String get accountReconcileStatementField => 'Statement balance';

  @override
  String accountReconcileDifference(String amount) {
    return 'Difference $amount';
  }

  @override
  String get accountReconcileCreateAdjustment =>
      'Post the difference as an adjustment';

  @override
  String get accountReconcileSubmit => 'Reconcile';

  @override
  String accountReconcileSuccess(int count) {
    return '$count transactions reconciled';
  }

  @override
  String get accountReconcileNoDifference => 'Already balanced — nothing to do';

  @override
  String get accountValuationValueField => 'Value';

  @override
  String get accountValuationDateField => 'Date';

  @override
  String get accountValuationSaved => 'Value saved';

  @override
  String get accountDetailTransactionsTitle => 'Transactions';

  @override
  String get transactionLoadMore => 'Load more';

  @override
  String get accountReconcileFailed =>
      'Reconcile failed — check the statement balance';

  @override
  String get fxRateLoading => 'Fetching rate…';

  @override
  String get fxRateSetRate => 'Set rate';

  @override
  String get fxRateSetRateTitle => 'Use your own rate';

  @override
  String get fxRateRateField => 'Exchange rate';

  @override
  String get fxRateInvalidRate => 'Enter a positive rate, e.g. 0.79';

  @override
  String get fxRateUseThisRate => 'Use this rate';

  @override
  String get fxRateStale => 'Stale';

  @override
  String fxRateApproximate(String amount) {
    return '≈ $amount';
  }

  @override
  String get fxRateUnavailableTitle => 'No exchange rate';

  @override
  String get linesEditorSplit => 'Split into lines';

  @override
  String get linesEditorTitle => 'Lines';

  @override
  String linesEditorLineLabel(int index) {
    return 'Line $index';
  }

  @override
  String linesEditorLineAmount(int index) {
    return 'Line $index amount';
  }

  @override
  String get linesEditorAddLine => 'Add a line';

  @override
  String linesEditorRemaining(String amount) {
    return '$amount left to allocate';
  }

  @override
  String transactionDateFullLabel(DateTime date) {
    final intl.DateFormat dateDateFormat = intl.DateFormat.yMMMd(localeName);
    final String dateString = dateDateFormat.format(date);

    return '$dateString';
  }

  @override
  String get importTargetAccount => 'Import into account';

  @override
  String get transferFrom => 'From account';

  @override
  String get transferTo => 'To account';

  @override
  String get transferAmountLabel => 'Amount';

  @override
  String get transferSentLabel => 'Sent';

  @override
  String get transferReceivedLabel => 'Received';

  @override
  String get transferUseTodayRate => 'Use today\'s rate';

  @override
  String get transferEnvelopeLeavesPlan => 'Envelope (money leaves the plan)';

  @override
  String get transferCrossEntityHint =>
      'Transfers between your entities convert into each entity\'s base currency. Money never appears or disappears.';

  @override
  String get budgetBreakdownTitle => 'Budget breakdown';

  @override
  String get budgetBreakdownHint => 'Tap the amount to see where it comes from';

  @override
  String get budgetBreakdownFxDifference => 'Exchange-rate difference';

  @override
  String get budgetBreakdownOverspentLastMonth => 'Overspent last month';

  @override
  String get budgetBreakdownAssignedInFuture => 'Assigned in future months';

  @override
  String get budgetBreakdownAvailable => 'Available in envelopes';

  @override
  String get budgetBreakdownUncategorised => 'Uncategorized transactions';

  @override
  String reviewTransactionsSelectedCount(int count) {
    return '$count selected';
  }

  @override
  String get transactionKindTransfer => 'Transfer';

  @override
  String transactionBaseEquivalent(String amount) {
    return '≈ $amount in base currency';
  }

  @override
  String get loadMoreButton => 'Load more';

  @override
  String creditCardOwes(String amount) {
    return 'Owes $amount';
  }

  @override
  String get setGoalSetAsideMonthlyLabel => 'Every month';

  @override
  String get setGoalTargetBalanceLabel => 'Target balance';

  @override
  String get setGoalTargetByDateLabel => 'By the date';

  @override
  String setGoalHaveAmount(String amount) {
    return 'To have $amount';
  }

  @override
  String get envelopeDeleteMoveHistoryTitle =>
      'Move its history to which envelope?';

  @override
  String get netWorthHeadlineEyebrow => 'Combined net worth';

  @override
  String get netWorthHistoryTitle => 'History';

  @override
  String get netWorthIncompleteLegend => 'Dashed where a currency has no rate';

  @override
  String netWorthNoRate(String currency) {
    return 'No $currency rate · not counted';
  }

  @override
  String get netWorthEntityIncomplete => 'Leaves out unconverted accounts';

  @override
  String netWorthRateDated(String rateLine, String date) {
    return '$rateLine · $date';
  }

  @override
  String get fxRateSourceMarket => 'market rate';

  @override
  String get fxRateSourceImplied => 'implied rate';

  @override
  String get fxRateSourceManual => 'your rate';

  @override
  String get fxRateSourceIdentity => 'same currency';

  @override
  String fxRateConvertsTo(String amount) {
    return 'Converts to about $amount';
  }

  @override
  String get accountDetailBalanceEyebrow => 'Balance';

  @override
  String get accountDetailValueEyebrow => 'Current value';

  @override
  String get accountReconcileClearedNow => 'Cleared in OpenBudget';

  @override
  String get accountReconcileMatches => 'Matches your statement';

  @override
  String accountValuationChange(String amount) {
    return '$amount since the last valuation';
  }

  @override
  String get accountHoldingsUnpriced => 'No price yet';

  @override
  String get accountHoldingsCostUnknown => 'Cost unknown';

  @override
  String get walletHoldingsNetworkSolana => 'Solana';

  @override
  String get walletHoldingsNetworkSolanaDevnet => 'Solana Devnet';

  @override
  String get walletHoldingsNetworkBitcoin => 'Bitcoin';

  @override
  String get walletHoldingsNetworkEthereum => 'Ethereum';

  @override
  String get walletHoldingsNetworkBase => 'Base';

  @override
  String get walletHoldingsNetworkArbitrumOne => 'Arbitrum One';

  @override
  String get walletHoldingsNetworkOpMainnet => 'OP Mainnet';

  @override
  String get walletHoldingsNetworkPolygonPos => 'Polygon PoS';

  @override
  String get walletHoldingsNetworkBnbSmartChain => 'BNB Smart Chain';

  @override
  String get walletHoldingsNetworkAvalancheCChain => 'Avalanche C-Chain';

  @override
  String get walletHoldingsNetworkTron => 'Tron';

  @override
  String get walletHoldingsNetworkXrpl => 'XRP Ledger';

  @override
  String get walletHoldingsNetworkHyperliquid => 'Hyperliquid';

  @override
  String get walletHoldingsNetworkDogecoin => 'Dogecoin';

  @override
  String get walletHoldingsNetworkLitecoin => 'Litecoin';

  @override
  String get walletHoldingsNetworkCardano => 'Cardano';

  @override
  String get walletHoldingsNetworkTon => 'TON';

  @override
  String get walletHoldingsNetworkSui => 'Sui';

  @override
  String get walletHoldingsNetworkAptos => 'Aptos';

  @override
  String walletHoldingsAgeMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count minutes ago',
      one: '1 minute ago',
      zero: 'less than a minute ago',
    );
    return '$_temp0';
  }

  @override
  String walletHoldingsAgeHours(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count hours ago',
      one: '1 hour ago',
    );
    return '$_temp0';
  }

  @override
  String walletHoldingsAgeDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count days ago',
      one: '1 day ago',
    );
    return '$_temp0';
  }

  @override
  String walletHoldingsReadAgo(String age) {
    return 'Read $age';
  }

  @override
  String get walletHoldingsNeverRead => 'Not read yet';

  @override
  String get walletHoldingsNothingCounted => 'Nothing counted';

  @override
  String walletHoldingsSectionSemantics(
    String network,
    String total,
    String status,
  ) {
    return '$network, $total, $status';
  }

  @override
  String walletHoldingsReadFailedWithAmounts(String network, String age) {
    return '$network couldn\'t be read. Showing amounts from $age.';
  }

  @override
  String walletHoldingsReadFailedWithoutAmounts(String network) {
    return '$network couldn\'t be read yet. There are no amounts to show.';
  }

  @override
  String get walletHoldingsStaked => 'Staked';

  @override
  String get walletHoldingsRewards => 'Rewards';

  @override
  String walletHoldingsOldPrice(String age) {
    return 'Price from $age';
  }

  @override
  String get walletHoldingsOldPriceUndated => 'Old price';

  @override
  String walletHoldingsHiddenTitle(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count hidden',
      one: '1 hidden',
    );
    return '$_temp0';
  }

  @override
  String walletHoldingsHiddenUnpriced(int count) {
    return '$count without a price';
  }

  @override
  String walletHoldingsHiddenSuspected(int count) {
    return '$count suspected spam';
  }

  @override
  String walletHoldingsHiddenByYou(int count) {
    return '$count hidden by you';
  }

  @override
  String get walletHoldingsReasonUnpriced => 'No price';

  @override
  String get walletHoldingsReasonSuspected => 'Suspected spam';

  @override
  String get walletHoldingsReasonHiddenByYou => 'Hidden by you';

  @override
  String walletHoldingsHiddenDetail(String network, String quantity) {
    return '$network · Quantity $quantity';
  }

  @override
  String get walletHoldingsShow => 'Show';

  @override
  String get walletHoldingsHide => 'Hide';

  @override
  String walletHoldingsShowSemantics(String name) {
    return 'Show $name';
  }

  @override
  String walletHoldingsHideSemantics(String name) {
    return 'Hide $name';
  }

  @override
  String walletHoldingsVerdictFailed(String name) {
    return 'Couldn\'t update $name. Try again.';
  }

  @override
  String transactionDetailAndDate(String detail, String date) {
    return '$detail · $date';
  }

  @override
  String netWorthChangeSince(String date) {
    return 'since $date';
  }

  @override
  String accountNoRateShort(String currency) {
    return 'No $currency rate';
  }

  @override
  String get universalCategoryIncomeEmployment => 'Employment income';

  @override
  String get universalCategoryIncomeSelfEmployment => 'Business turnover';

  @override
  String get universalCategoryIncomeInterest => 'Interest';

  @override
  String get universalCategoryIncomeDividends => 'Dividends';

  @override
  String get universalCategoryIncomeRent => 'Rent';

  @override
  String get universalCategoryIncomePension => 'Pension income';

  @override
  String get universalCategoryIncomeCapitalGainsProceeds =>
      'Asset sale proceeds';

  @override
  String get universalCategoryIncomeCapitalGainsCost =>
      'Asset acquisition cost';

  @override
  String get universalCategoryIncomeDigitalAssetProceeds =>
      'Digital asset sale proceeds';

  @override
  String get universalCategoryIncomeDigitalAssetCost =>
      'Digital asset acquisition cost';

  @override
  String get universalCategoryIncomeDigitalAssetIncome =>
      'Digital asset income';

  @override
  String get universalCategoryIncomeOther => 'Other income';

  @override
  String get universalCategoryExpenseCostOfGoods => 'Cost of goods';

  @override
  String get universalCategoryExpenseOffice => 'Office supplies';

  @override
  String get universalCategoryExpenseRent => 'Rent';

  @override
  String get universalCategoryExpenseUtilities => 'Utilities';

  @override
  String get universalCategoryExpensePhoneAndInternet => 'Phone and internet';

  @override
  String get universalCategoryExpenseSoftware => 'Software';

  @override
  String get universalCategoryExpenseTravel => 'Travel';

  @override
  String get universalCategoryExpenseVehicle => 'Vehicle';

  @override
  String get universalCategoryExpenseMeals => 'Meals and entertainment';

  @override
  String get universalCategoryExpenseProfessionalFees => 'Professional fees';

  @override
  String get universalCategoryExpenseInsurance => 'Insurance';

  @override
  String get universalCategoryExpenseEquipment => 'Equipment';

  @override
  String get universalCategoryExpenseWages => 'Staff costs';

  @override
  String get universalCategoryExpenseBankFees => 'Bank fees';

  @override
  String get universalCategoryExpenseMarketing => 'Marketing';

  @override
  String get universalCategoryExpenseTraining => 'Training';

  @override
  String get universalCategoryExpenseOther => 'Other business expenses';

  @override
  String get universalCategoryReliefPension => 'Pension contributions';

  @override
  String get universalCategoryReliefCharitable => 'Charitable gifts';

  @override
  String get universalCategoryReliefMedical => 'Medical';

  @override
  String get universalCategoryReliefEducation => 'Education';

  @override
  String get universalCategoryReliefChildcare => 'Childcare';

  @override
  String get universalCategoryReliefMortgageInterest => 'Mortgage interest';

  @override
  String get universalCategoryReliefSocialContributions =>
      'Social contributions';

  @override
  String get universalCategoryTaxIncomeTaxWithheld => 'Income tax withheld';

  @override
  String get universalCategoryTaxInstalments => 'Tax instalments';

  @override
  String get universalCategoryTaxSalesTaxPaid => 'Sales tax paid on purchases';

  @override
  String get universalCategoryTaxSalesTaxCollected =>
      'Sales tax collected on sales';

  @override
  String get universalCategoryOutOfScopeTransfers => 'Transfers';

  @override
  String get universalCategoryOutOfScopeLoans => 'Loans';

  @override
  String get universalCategoryOutOfScopeGiftsReceived => 'Gifts received';

  @override
  String get universalCategoryOutOfScopeOwnerCapitalAndDrawings =>
      'Owner capital and drawings';

  @override
  String get walletAddIntro =>
      'Paste an address or extended public key. OpenBudget only reads your wallet: it never holds a key and can\'t move anything.';

  @override
  String get walletAddFieldLabel => 'Wallet address';

  @override
  String get walletAddFieldHint => 'Paste an address or extended public key';

  @override
  String get walletAddButton => 'Add wallet';

  @override
  String get walletAddInvalidInput =>
      'That doesn\'t look like a wallet address.';

  @override
  String get walletAddInvalidChecksum =>
      'One character is wrong. Check the address and try again.';

  @override
  String get walletAddInvalidKey =>
      'That extended key isn\'t one OpenBudget recognizes.';

  @override
  String get walletAddRefusedPrivateKeyTitle => 'That\'s a private key';

  @override
  String get walletAddRefusedPrivateKeyMessage =>
      'OpenBudget never needs it. We cleared the field. Don\'t share it with anyone.';

  @override
  String get walletAddRefusedEvmKeyTitle => 'That looks like a private key';

  @override
  String get walletAddRefusedEvmKeyMessage =>
      'That looks like a private key, not an address. OpenBudget never needs it. We cleared the field.';

  @override
  String get walletAddRefusedTestnetTitle => 'Mainnet only';

  @override
  String get walletAddRefusedTestnetMessage =>
      'OpenBudget only supports mainnet addresses.';

  @override
  String get walletAddRefusedMultisigTitle =>
      'Multisig keys aren\'t supported yet';

  @override
  String get walletAddRefusedMultisigMessage =>
      'A multisig wallet needs every co-signer\'s key. That\'s coming later.';

  @override
  String get walletAddRefusedExchangeTitle => 'That\'s an exchange account';

  @override
  String get walletAddRefusedExchangeMessage =>
      'That X-address points at an exchange account. Use the address for your own account.';

  @override
  String walletAddDetectedAddress(String chain) {
    return 'A $chain address.';
  }

  @override
  String walletAddDetectedKey(String chain) {
    return 'A $chain extended public key. OpenBudget finds every address it makes, and never needs a private key.';
  }

  @override
  String walletAddDetectedEvm(int count) {
    return 'One address that can hold assets on $count networks.';
  }

  @override
  String walletAddStampMore(int count) {
    return '+ $count';
  }

  @override
  String get walletAddScriptTypeUnknown =>
      'We\'ll check which kind of address this key makes.';

  @override
  String get walletAddWhichChain => 'Which chain is this address on?';

  @override
  String walletAddUnavailableTitle(String chain) {
    return '$chain isn\'t available yet';
  }

  @override
  String get walletAddUnavailableMessage =>
      'OpenBudget can\'t read that chain right now. Try again later.';

  @override
  String walletAddPreviewLoading(String networks) {
    return 'Looking for assets on $networks…';
  }

  @override
  String get walletAddPickerTitle => 'Where should OpenBudget look?';

  @override
  String get walletAddPickerHint =>
      'Tap a chain to include it or leave it out. Ethereum is always read, because that\'s where your address lives.';

  @override
  String get walletAddNetworkNothing => 'Nothing';

  @override
  String get walletAddNetworkNoPrice => 'No price';

  @override
  String get walletAddNetworkUnreadable => 'Can\'t read';

  @override
  String get walletAddPreviewFailedTitle => 'Couldn\'t look ahead';

  @override
  String get walletAddPreviewFailedMessage =>
      'We couldn\'t check which chains hold assets. You can still add the wallet. It will read Ethereum.';

  @override
  String get walletAddPreviewRateLimitedMessage =>
      'You\'ve looked up a lot of wallets. Try again in a little while, or add this one now and it will read Ethereum.';

  @override
  String get walletAddPreviewRetry => 'Try again';

  @override
  String walletAddNamesTwo(String first, String second) {
    return '$first and $second';
  }

  @override
  String walletAddNamesThree(String first, String second, String third) {
    return '$first, $second and $third';
  }

  @override
  String walletAddNamesMore(
    String first,
    String second,
    String third,
    int count,
  ) {
    return '$first, $second, $third and $count more';
  }

  @override
  String walletAddReading(String networks) {
    return 'Reading $networks…';
  }

  @override
  String get walletAddReadingHint => 'The first read takes a few seconds.';

  @override
  String get walletAddUnreadableTitle => 'Couldn\'t read your wallet';

  @override
  String walletAddUnreadableMessage(String networks) {
    return 'Couldn\'t reach $networks. The wallet is in your accounts, and OpenBudget will keep trying.';
  }

  @override
  String get walletAddRetry => 'Try again';

  @override
  String get walletAddFailedTitle => 'Couldn\'t add the wallet';

  @override
  String get walletAddFailedMessage =>
      'Something went wrong. Check your connection and try again.';

  @override
  String get walletAddedPostmark => 'Added';

  @override
  String walletAddedPostmarkChains(int count) {
    return '$count chains';
  }

  @override
  String get walletAddedTitle => 'Wallet added';

  @override
  String walletAddedMessage(String accountName) {
    return '$accountName is in your accounts. Its holdings show in the account\'s details.';
  }

  @override
  String walletAddAccountNameAddress(String chain, String address) {
    return '$chain wallet ($address)';
  }

  @override
  String walletAddAccountNameKey(String chain, String keyType) {
    return '$chain wallet, $keyType';
  }

  @override
  String get walletAddStampDetected => 'detected';

  @override
  String get walletAddStampIncluded => 'included';

  @override
  String get walletAddStampLeftOut => 'left out';

  @override
  String walletAddPickerSelectedCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count networks selected',
      one: '1 network selected',
    );
    return '$_temp0';
  }

  @override
  String get walletSettingsButton => 'Wallet settings';

  @override
  String get walletSettingsTitle => 'Wallet settings';

  @override
  String get walletSettingsNameLabel => 'Wallet name';

  @override
  String get walletSettingsNameSave => 'Save name';

  @override
  String get walletSettingsNameSaved => 'Wallet renamed';

  @override
  String get walletSettingsNameFailed =>
      'Couldn\'t rename the wallet. Try again.';

  @override
  String get walletSettingsNetworksTitle => 'Chains OpenBudget reads';

  @override
  String get walletSettingsNotRead => 'Not read';

  @override
  String get walletSettingsNetworksSave => 'Save chains';

  @override
  String get walletSettingsNetworksSaved => 'Chains updated';

  @override
  String get walletSettingsNetworksFailed =>
      'Couldn\'t update the chains. Try again.';

  @override
  String walletSettingsNetworksReadFailed(String networks) {
    return 'Saved, but $networks couldn\'t be read yet. OpenBudget will keep trying.';
  }

  @override
  String walletSettingsSingleChain(String chain) {
    return '$chain wallets are read on one chain, so there\'s nothing to choose.';
  }

  @override
  String get walletSettingsLookAhead => 'Look for assets on other chains';

  @override
  String walletSettingsFoundTitle(String networks) {
    return 'Found assets on $networks';
  }

  @override
  String get walletSettingsFoundMessage =>
      'They\'re picked above. Save the chains to start reading them.';

  @override
  String get walletSettingsNothingTitle => 'Nothing new found';

  @override
  String walletSettingsNothingMessage(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other:
          'OpenBudget looked at $count other chains and found no assets there.',
      one: 'OpenBudget looked at 1 other chain and found no assets there.',
    );
    return '$_temp0';
  }

  @override
  String get walletSettingsLookAheadFailedMessage =>
      'We couldn\'t check the other chains. Try again in a moment.';

  @override
  String get walletSettingsLookAheadRateLimited =>
      'You\'ve looked up a lot of wallets. Try again in a little while.';

  @override
  String walletSettingsRemoveTitle(String networks) {
    return 'Stop reading $networks?';
  }

  @override
  String walletSettingsRemoveMessage(String amount, String networks) {
    return '$amount on $networks will drop out of your net worth. Your assets stay where they are, and you can add the chain back any time.';
  }

  @override
  String get walletSettingsRemoveConfirm => 'Stop reading';

  @override
  String get walletSettingsRemoveCancel => 'Keep reading';

  @override
  String get walletSettingsDisconnectTitle => 'Disconnect';

  @override
  String get walletSettingsDisconnectHint =>
      'OpenBudget stops reading this wallet. The account and its history stay in your accounts.';

  @override
  String get walletSettingsDisconnectButton => 'Disconnect wallet';

  @override
  String walletSettingsDisconnectConfirmTitle(String name) {
    return 'Disconnect $name?';
  }

  @override
  String get walletSettingsDisconnectConfirmMessage =>
      'OpenBudget stops reading this wallet and its value stops updating. The account and its history stay, and you can add the wallet again later.';

  @override
  String get walletSettingsDisconnectConfirm => 'Disconnect';

  @override
  String get walletSettingsDisconnectCancel => 'Keep wallet';

  @override
  String get walletSettingsDisconnected => 'Wallet disconnected';

  @override
  String get walletSettingsDisconnectFailed =>
      'Couldn\'t disconnect the wallet. Try again.';

  @override
  String get walletSettingsAllRead =>
      'OpenBudget already reads every chain this address can use.';

  @override
  String get loadProblemOffline =>
      'OpenBudget couldn\'t reach the server. Check your connection and try again.';

  @override
  String get loadProblemSignedOut =>
      'Your session has ended. Sign in again to continue.';

  @override
  String get loadProblemNotFound =>
      'This may have been deleted, or you no longer have access to it.';

  @override
  String get loadProblemGeneric =>
      'Something went wrong on our side. Try again in a moment.';

  @override
  String get budgetMonthLongPressHint => 'choose a month';

  @override
  String get transactionFlagLongPressHint => 'set a flag';
}
