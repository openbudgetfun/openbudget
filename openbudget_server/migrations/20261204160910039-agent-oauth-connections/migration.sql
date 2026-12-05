BEGIN;

--
-- Function: gen_random_uuid_v7()
-- Source: https://gist.github.com/kjmph/5bd772b2c2df145aa645b837da7eca74
-- License: MIT (copyright notice included on the generator source code).
--
create or replace function gen_random_uuid_v7()
returns uuid
as $$
begin
  -- use random v4 uuid as starting point (which has the same variant we need)
  -- then overlay timestamp
  -- then set version 7 by flipping the 2 and 1 bit in the version 4 string
  return encode(
    set_bit(
      set_bit(
        overlay(uuid_send(gen_random_uuid())
                placing substring(int8send(floor(extract(epoch from clock_timestamp()) * 1000)::bigint) from 3)
                from 1 for 6
        ),
        52, 1
      ),
      53, 1
    ),
    'hex')::uuid;
end
$$
language plpgsql
volatile;

--
-- ACTION ALTER TABLE
--
ALTER TABLE "agent_access_token" ADD COLUMN "canWrite" boolean NOT NULL DEFAULT false;
--
-- ACTION CREATE TABLE
--
CREATE TABLE "agent_oauth_client" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "clientId" text NOT NULL,
    "clientName" text NOT NULL,
    "redirectUris" json NOT NULL,
    "registration" text NOT NULL,
    "clientUri" text,
    "rotateRefreshTokens" boolean NOT NULL DEFAULT true,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "fetchedAt" timestamp without time zone
);

-- Indexes
CREATE UNIQUE INDEX "agent_oauth_client_id_unique_idx" ON "agent_oauth_client" USING btree ("clientId");

--
-- ACTION CREATE TABLE
--
CREATE TABLE "agent_oauth_grant" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "clientId" text NOT NULL,
    "clientName" text NOT NULL,
    "accessLevel" text NOT NULL,
    "resource" text NOT NULL,
    "refreshTokenHash" text NOT NULL,
    "refreshExpiresAt" timestamp without time zone NOT NULL,
    "createdAt" timestamp without time zone NOT NULL,
    "lastUsedAt" timestamp without time zone,
    "revokedAt" timestamp without time zone
);

-- Indexes
CREATE UNIQUE INDEX "agent_oauth_grant_refresh_unique_idx" ON "agent_oauth_grant" USING btree ("refreshTokenHash");
CREATE INDEX "agent_oauth_grant_user_idx" ON "agent_oauth_grant" USING btree ("userId", "createdAt");

--
-- ACTION CREATE TABLE
--
CREATE TABLE "agent_oauth_request" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "handle" text NOT NULL,
    "clientId" text NOT NULL,
    "redirectUri" text NOT NULL,
    "state" text,
    "codeChallenge" text NOT NULL,
    "scope" text NOT NULL,
    "resource" text NOT NULL,
    "createdAt" timestamp without time zone NOT NULL,
    "expiresAt" timestamp without time zone NOT NULL,
    "userId" uuid,
    "accessLevel" text,
    "codeHash" text,
    "codeExpiresAt" timestamp without time zone,
    "usedAt" timestamp without time zone,
    "deniedAt" timestamp without time zone,
    "grantId" uuid
);

-- Indexes
CREATE UNIQUE INDEX "agent_oauth_request_handle_unique_idx" ON "agent_oauth_request" USING btree ("handle");
CREATE INDEX "agent_oauth_request_code_idx" ON "agent_oauth_request" USING btree ("codeHash");
CREATE INDEX "agent_oauth_request_expiry_idx" ON "agent_oauth_request" USING btree ("expiresAt");

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "agent_oauth_grant"
    ADD CONSTRAINT "agent_oauth_grant_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;


--
-- MIGRATION VERSION FOR openbudget
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('openbudget', '20261204160910039-agent-oauth-connections', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20261204160910039-agent-oauth-connections', "timestamp" = now();

--
-- MIGRATION VERSION FOR serverpod
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('serverpod', '20260824182259319', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20260824182259319', "timestamp" = now();

--
-- MIGRATION VERSION FOR serverpod_auth_idp
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('serverpod_auth_idp', '20261015164015382', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20261015164015382', "timestamp" = now();

--
-- MIGRATION VERSION FOR serverpod_auth_core
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('serverpod_auth_core', '20260924105232991', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20260924105232991', "timestamp" = now();


COMMIT;
