import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/members/member_service.dart';
import 'package:serverpod/serverpod.dart' show UuidValue;
import 'package:test/test.dart';

import '../integration/helpers/auth_helper.dart';
import '../integration/test_tools/serverpod_test_tools.dart';

void main() {
  withServerpod('Given MemberEndpoint', (sessionBuilder, endpoints) {
    late TestSessionBuilder owner;
    late TestSessionBuilder alice;
    late TestSessionBuilder bob;
    late UuidValue ownerId;
    late UuidValue aliceId;
    late UuidValue bobId;
    late Entity entity;

    setUp(() async {
      final o = await createAuthenticatedUser(sessionBuilder);
      final a = await createAuthenticatedUser(sessionBuilder);
      final b = await createAuthenticatedUser(sessionBuilder);
      owner = o.session;
      alice = a.session;
      bob = b.session;
      ownerId = o.userId;
      aliceId = a.userId;
      bobId = b.userId;
      entity = await endpoints.entity.create(
        owner,
        'Household',
        EntityKind.individual,
        'GB',
        'GBP',
        'Europe/London',
      );
    });

    tearDown(() {
      MemberService.now = () => DateTime.now().toUtc();
    });

    Future<void> join(TestSessionBuilder who, EntityRole role) async {
      final created = await endpoints.member.invite(owner, entity.id!, role);
      await endpoints.member.acceptInvite(who, created.token);
    }

    Matcher throwsForbidden() => throwsA(isA<ForbiddenException>());
    Matcher throwsNotFound() => throwsA(isA<NotFoundException>());

    group('when the owner invites by link', () {
      test(
        'then the invitee sees a preview and joins with that role',
        () async {
          final created = await endpoints.member.invite(
            owner,
            entity.id!,
            EntityRole.editor,
          );
          expect(created.token, startsWith('obi_'));
          expect(created.emailSent, isFalse);

          final preview = await endpoints.member.previewInvite(
            alice,
            created.token,
          );
          expect(preview.entityName, 'Household');
          expect(preview.role, EntityRole.editor);
          expect(preview.alreadyMember, isFalse);

          final joined = await endpoints.member.acceptInvite(
            alice,
            created.token,
          );
          expect(joined.id, entity.id);

          final listed = await endpoints.entity.list(alice);
          expect(listed.map((e) => e.id), [entity.id]);
          final summaries = await endpoints.entity.listSummaries(alice);
          expect(summaries.single.role, EntityRole.editor);
          final ownSummaries = await endpoints.entity.listSummaries(owner);
          expect(ownSummaries.single.role, EntityRole.owner);

          final people = await endpoints.member.list(owner, entity.id!);
          expect(people.map((p) => p.role), [
            EntityRole.owner,
            EntityRole.editor,
          ]);
          expect(people.first.userId, ownerId);
          expect(people.first.isYou, isTrue);
          expect(people.last.userId, aliceId);
        },
      );

      test('then the link works only once', () async {
        final created = await endpoints.member.invite(
          owner,
          entity.id!,
          EntityRole.viewer,
        );
        await endpoints.member.acceptInvite(alice, created.token);
        await expectLater(
          endpoints.member.acceptInvite(bob, created.token),
          throwsNotFound(),
        );
        await expectLater(
          endpoints.member.previewInvite(bob, created.token),
          throwsNotFound(),
        );
      });

      test('then an expired or cancelled link is refused', () async {
        final expired = await endpoints.member.invite(
          owner,
          entity.id!,
          EntityRole.viewer,
        );
        MemberService.now = () => DateTime.now().toUtc().add(
          MemberService.inviteLifetime + const Duration(minutes: 1),
        );
        await expectLater(
          endpoints.member.acceptInvite(alice, expired.token),
          throwsNotFound(),
        );
        MemberService.now = () => DateTime.now().toUtc();

        final cancelled = await endpoints.member.invite(
          owner,
          entity.id!,
          EntityRole.viewer,
        );
        expect(
          (await endpoints.member.listInvites(owner, entity.id!)).map(
            (i) => i.id,
          ),
          contains(cancelled.invite.id),
        );
        await endpoints.member.revokeInvite(owner, cancelled.invite.id);
        await expectLater(
          endpoints.member.acceptInvite(alice, cancelled.token),
          throwsNotFound(),
        );
        expect(
          (await endpoints.member.listInvites(owner, entity.id!)).map(
            (i) => i.id,
          ),
          isNot(contains(cancelled.invite.id)),
        );
      });

      test('then an invite for an email refuses another account', () async {
        final created = await endpoints.member.invite(
          owner,
          entity.id!,
          EntityRole.editor,
          email: ' Someone@Example.com ',
        );
        expect(created.invite.email, 'someone@example.com');
        await expectLater(
          endpoints.member.acceptInvite(alice, created.token),
          throwsForbidden(),
        );
        expect(await endpoints.entity.list(alice), isEmpty);
      });

      test('then nobody can be invited as owner', () async {
        await expectLater(
          endpoints.member.invite(owner, entity.id!, EntityRole.owner),
          throwsA(isA<ValidationException>()),
        );
      });
    });

    group('when roles decide what a member may do', () {
      test(
        'then an editor moves money but cannot run the owner tasks',
        () async {
          await join(alice, EntityRole.editor);

          final category = await endpoints.category.create(
            alice,
            entity.id!,
            'Bills',
          );
          expect(category.entityId, entity.id);
          await expectLater(
            endpoints.entity.exportData(alice, entity.id!),
            throwsForbidden(),
          );
          await expectLater(
            endpoints.entity.delete(alice, entity.id!, 'Household'),
            throwsForbidden(),
          );
          await expectLater(
            endpoints.entity.update(alice, entity.id!, name: 'Mine now'),
            throwsForbidden(),
          );
          await expectLater(
            endpoints.member.invite(alice, entity.id!, EntityRole.viewer),
            throwsForbidden(),
          );
        },
      );

      test('then a viewer reads but changes nothing', () async {
        await endpoints.category.create(owner, entity.id!, 'Bills');
        await join(alice, EntityRole.viewer);

        final categories = await endpoints.category.list(alice, entity.id!);
        expect(categories.map((c) => c.name), contains('Bills'));
        expect((await endpoints.entity.get(alice, entity.id!)).id, entity.id);
        await expectLater(
          endpoints.category.create(alice, entity.id!, 'Fun'),
          throwsForbidden(),
        );
      });

      test(
        'then an accountant reads the books but cannot move envelope money',
        () async {
          await join(alice, EntityRole.accountant);

          expect(await endpoints.tax.getProfile(alice, entity.id!), isNull);
          await expectLater(
            endpoints.category.create(alice, entity.id!, 'Fun'),
            throwsForbidden(),
          );
        },
      );

      test('then a stranger cannot see the people list', () async {
        await expectLater(
          endpoints.member.list(bob, entity.id!),
          throwsForbidden(),
        );
      });
    });

    group('when admins manage people', () {
      test('then an admin invites below them but not another admin', () async {
        await join(alice, EntityRole.admin);

        final invite = await endpoints.member.invite(
          alice,
          entity.id!,
          EntityRole.accountant,
        );
        await endpoints.member.acceptInvite(bob, invite.token);
        expect(
          (await endpoints.entity.listSummaries(bob)).single.role,
          EntityRole.accountant,
        );
        await expectLater(
          endpoints.member.invite(alice, entity.id!, EntityRole.admin),
          throwsForbidden(),
        );
      });

      test('then an admin cannot demote or remove another admin', () async {
        await join(alice, EntityRole.admin);
        await join(bob, EntityRole.admin);

        await expectLater(
          endpoints.member.changeRole(
            alice,
            entity.id!,
            bobId,
            EntityRole.viewer,
          ),
          throwsForbidden(),
        );
        await expectLater(
          endpoints.member.remove(alice, entity.id!, bobId),
          throwsForbidden(),
        );
      });

      test('then the owner changes a role and it takes effect', () async {
        await join(alice, EntityRole.editor);
        final changed = await endpoints.member.changeRole(
          owner,
          entity.id!,
          aliceId,
          EntityRole.viewer,
        );
        expect(changed.role, EntityRole.viewer);
        await expectLater(
          endpoints.category.create(alice, entity.id!, 'Fun'),
          throwsForbidden(),
        );
      });

      test('then the owner cannot be changed or removed', () async {
        await join(alice, EntityRole.admin);
        await expectLater(
          endpoints.member.remove(alice, entity.id!, ownerId),
          throwsNotFound(),
        );
        await expectLater(
          endpoints.member.changeRole(
            owner,
            entity.id!,
            aliceId,
            EntityRole.owner,
          ),
          throwsA(isA<ValidationException>()),
        );
      });

      test('then a member can leave and loses access', () async {
        await join(alice, EntityRole.editor);
        await endpoints.member.remove(alice, entity.id!, aliceId);

        expect(await endpoints.entity.list(alice), isEmpty);
        await expectLater(
          endpoints.category.list(alice, entity.id!),
          throwsForbidden(),
        );
      });

      test('then a repeat invite to a member keeps their role', () async {
        await join(alice, EntityRole.editor);
        final again = await endpoints.member.invite(
          owner,
          entity.id!,
          EntityRole.viewer,
        );
        final preview = await endpoints.member.previewInvite(
          alice,
          again.token,
        );
        expect(preview.alreadyMember, isTrue);
        await endpoints.member.acceptInvite(alice, again.token);
        expect(
          (await endpoints.entity.listSummaries(alice)).single.role,
          EntityRole.editor,
        );
      });
    });
  });
}
