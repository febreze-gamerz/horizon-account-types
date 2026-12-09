# Offline and Ely.by accounts

Accounts have a kind (`AccountKind` in `launcher/src/account.rs`): `microsoft` (the default, and
the only kind older `accounts.json` files can contain), `offline`, or `ely`. Each kind keeps its
own secrets and never shares them with another kind.

## Storage

- `accounts.json` keeps name, UUID, selection and the kind. Microsoft accounts don't write the
  kind, so their file is unchanged.
- Microsoft secrets stay in the keychain under the profile UUID (unchanged).
- Ely.by secrets live in the keychain under `ely:<uuid>` (`account/ely.rs`).
- Offline accounts hold no secret.

## Offline

`horizon-launcher account offline <name>` adds a Minecraft username (3 to 16 letters, digits or
underscores). The UUID is the one vanilla offline mode derives from the name
(`account/offline.rs`). A duplicate UUID, or an offline name that differs only in case, is refused.
Java Edition instances launch with the name, the UUID, user type `legacy` and no token.

## Ely.by

`HORIZON_ELY_CLIENT_ID` (build time or run time) must hold Horizon's own Ely.by OAuth client ID.
AstralRinth's client ID must not be reused. Without it, sign-in says it isn't configured.

`horizon-launcher account ely-sign-in` runs the OAuth device-code flow (`account.ely.by`), reads
the profile, and stores the tokens. At each Java launch the token is validated with
`authserver.ely.by` and refreshed when needed. A refusal is an error, never an offline start.
The game gets user type `mojang` and `-javaagent:<jar>=ely.by`, where the jar is authlib-injector
1.2.8 from the official GitHub release. It is pinned by SHA-256 and not used unless the checksum
matches.

## Ownership gate

The owner gate (Microsoft accounts must own Minecraft: Java Edition) applies only to Microsoft
accounts. Selecting an offline or Ely.by account skips it. This is a licensing decision and
should be confirmed before release.

## Settings UI

Settings → Accounts includes an offline username field and an Ely.by device-code sign-in flow.
The Ely.by code is displayed in Horizon, can be copied, and opens the HTTPS verification page in
the browser. The Microsoft sign-in flow remains separate. The same alternate-account controls are
available in the glass and standard Settings layouts.

## Limits

- Horizon's own native game plays only with a Microsoft account. Selecting an offline or Ely.by
  account there is refused with a message that says to use a Java Edition instance. The native
  client's session file accepts only `msa`, and its online join goes through Minecraft Services,
  so neither offline nor Ely.by sessions are implemented for it.
- Skins and capes for offline and Ely.by accounts are not fetched.
- Signing out of an Ely.by account deletes its local tokens only; it doesn't revoke them at Ely.by.
