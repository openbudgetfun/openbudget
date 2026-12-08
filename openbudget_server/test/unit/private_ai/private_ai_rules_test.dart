import 'package:openbudget_server/src/billing/billing_plan.dart';
import 'package:openbudget_server/src/billing/revenuecat_event_parser.dart';
import 'package:openbudget_server/src/billing/stripe_subscription_parser.dart';
import 'package:openbudget_server/src/private_ai/private_ai_config.dart';
import 'package:openbudget_server/src/private_ai/private_ai_relay.dart';
import 'package:test/test.dart';

void main() {
  group('Given the enclave usage header', () {
    test('then tokens, model and cost are read, cost rounded up', () {
      final usage = PrivateAiUsage.parse(
        'prompt=67,completion=42,total=109,model=deepseek-v4-1-flash,'
        'cost_usd=0.0000021',
      )!;
      expect(usage.promptTokens, 67);
      expect(usage.completionTokens, 42);
      expect(usage.model, 'deepseek-v4-1-flash');
      expect(usage.costMicroUsd, 3);
    });

    test('then a missing or meaningless header is no usage', () {
      expect(PrivateAiUsage.parse(null), isNull);
      expect(PrivateAiUsage.parse(''), isNull);
      expect(PrivateAiUsage.parse('model=x'), isNull);
    });

    test('then negative or non-finite values are refused', () {
      expect(PrivateAiUsage.parse('prompt=-1,completion=2'), isNull);
      expect(PrivateAiUsage.parse('prompt=1,cost_usd=-0.1'), isNull);
      expect(PrivateAiUsage.parse('prompt=1,cost_usd=NaN'), isNull);
    });
  });

  group('Given what to charge for an answered call', () {
    const rate = PrivateModelRate(
      inputMicroUsdPerMillion: 1000000,
      outputMicroUsdPerMillion: 4000000,
    );

    test('then the cost the enclave reported wins', () {
      expect(
        PrivateAiRelay.chargeMicroUsd(
          usage: const PrivateAiUsage(
            promptTokens: 1000,
            completionTokens: 1000,
            costMicroUsd: 7,
          ),
          rate: rate,
          holdMicroUsd: 50000,
        ),
        7,
      );
    });

    test('then reported tokens are priced at the ceiling rates', () {
      expect(
        PrivateAiRelay.chargeMicroUsd(
          usage: const PrivateAiUsage(
            promptTokens: 1000,
            completionTokens: 500,
          ),
          rate: rate,
          holdMicroUsd: 50000,
        ),
        // 1000 x $1/M + 500 x $4/M = $0.003.
        3000,
      );
    });

    test('then a reply that hides its usage costs the whole hold', () {
      expect(
        PrivateAiRelay.chargeMicroUsd(
          usage: null,
          rate: rate,
          holdMicroUsd: 50000,
        ),
        50000,
      );
    });

    test('then the hold covers every byte as a token and the output cap', () {
      expect(
        PrivateAiRelay.chatHoldMicroUsd(rate, 10000),
        // 10000 x $1/M + 8192 x $4/M = $0.042768.
        42768,
      );
    });
  });

  group('Given an enclave URL from the device', () {
    bool allowed(String url) => PrivateAiConfig.isEnclaveUrl(Uri.parse(url));

    test('then HTTPS on the provider host or a subdomain is allowed', () {
      expect(allowed('https://inference.tinfoil.sh'), isTrue);
      expect(allowed('https://inference.tinfoil.sh/'), isTrue);
      expect(allowed('https://tinfoil.sh'), isTrue);
    });

    test('then anything that could reach another host is refused', () {
      expect(allowed('http://inference.tinfoil.sh'), isFalse);
      expect(allowed('https://tinfoil.sh.example.com'), isFalse);
      expect(allowed('https://eviltinfoil.sh'), isFalse);
      expect(allowed('https://user:pw@inference.tinfoil.sh'), isFalse);
      expect(allowed('https://inference.tinfoil.sh:8443'), isFalse);
      expect(allowed('https://inference.tinfoil.sh/v1'), isFalse);
      expect(allowed('https://inference.tinfoil.sh?x=1'), isFalse);
    });
  });

  group('Given the plans', () {
    test('then only Private includes privacy mode', () {
      expect(BillingPlan.includesPrivacy(BillingPlan.privateId), isTrue);
      expect(BillingPlan.includesPrivacy(BillingPlan.id), isFalse);
      expect(BillingPlan.includesPrivacy(null), isFalse);
    });

    test('then a store product is Private only by its exact id', () {
      expect(
        RevenueCatEventParser.planForProduct('openbudget_private_monthly'),
        BillingPlan.privateId,
      );
      expect(
        RevenueCatEventParser.planForProduct('openbudget_plus_monthly'),
        isNull,
      );
      expect(RevenueCatEventParser.planForProduct(null), isNull);
    });

    test('then Stripe plan metadata is kept only when it names a plan', () {
      Map<String, Object?> subscription(String? plan) => {
        'id': 'sub_1',
        'status': 'active',
        'metadata': {
          'user_id': '20000000-0000-4000-a000-000000000010',
          'plan': ?plan,
        },
        'current_period_start': 1793491200,
        'current_period_end': 1796083200,
      };
      final now = DateTime.utc(2026, 11, 15);
      expect(
        StripeSubscriptionParser.parse(
          subscription('openbudget_private_monthly'),
          now: now,
        )?.planId,
        BillingPlan.privateId,
      );
      expect(
        StripeSubscriptionParser.parse(
          subscription('free_forever'),
          now: now,
        )?.planId,
        isNull,
      );
      expect(
        StripeSubscriptionParser.parse(subscription(null), now: now)?.planId,
        isNull,
      );
    });
  });
}
