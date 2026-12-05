import 'package:openbudget_server/src/agent/oauth/agent_oauth_rate_limiter.dart';
import 'package:test/test.dart';

void main() {
  group('Given AgentOAuthRateLimiter', () {
    test('then each address gets its own window per route', () {
      var now = DateTime.utc(2026, 12, 5, 12);
      final limiter = AgentOAuthRateLimiter(
        limits: const {'register': 2},
        clock: () => now,
      );
      expect(limiter.allow('register', '203.0.113.1'), isTrue);
      expect(limiter.allow('register', '203.0.113.1'), isTrue);
      expect(limiter.allow('register', '203.0.113.1'), isFalse);
      expect(limiter.allow('register', '203.0.113.2'), isTrue);
      expect(limiter.allow('metadata', '203.0.113.1'), isTrue);

      now = now.add(const Duration(minutes: 1));
      expect(limiter.allow('register', '203.0.113.1'), isTrue);
    });

    test('then the defaults are generous for app servers', () {
      final limiter = AgentOAuthRateLimiter();
      for (var i = 0; i < 600; i++) {
        expect(limiter.allow('token', '198.51.100.7'), isTrue);
      }
      expect(limiter.allow('token', '198.51.100.7'), isFalse);
    });

    group('when reading the client address', () {
      test('then no trusted proxy means the connection address', () {
        expect(
          AgentOAuthRateLimiter.clientAddress(
            remote: '10.0.0.5',
            forwardedFor: '203.0.113.9',
          ),
          '10.0.0.5',
        );
      });

      test("then Google's load balancer gives the client's address", () {
        // The client may send its own header; the load balancer appends
        // the client's address and its own, then connects from a front end.
        expect(
          AgentOAuthRateLimiter.clientAddress(
            remote: '35.191.0.1',
            forwardedFor: '1.2.3.4, 203.0.113.9, 34.120.0.1',
            trustedHops: 2,
          ),
          '203.0.113.9',
        );
      });

      test('then a short header never reads past its start', () {
        expect(
          AgentOAuthRateLimiter.clientAddress(
            remote: '10.0.0.5',
            forwardedFor: '',
            trustedHops: 2,
          ),
          '10.0.0.5',
        );
        expect(
          AgentOAuthRateLimiter.clientAddress(
            remote: '10.0.0.5',
            forwardedFor: '203.0.113.9',
            trustedHops: 3,
          ),
          '203.0.113.9',
        );
      });
    });
  });
}
