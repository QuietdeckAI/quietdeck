-- The phone app's sign-ins (sc-9230): an auth session whose token the app sends as `Authorization: Bearer qdp_…`
-- instead of a cookie. `phone` is the phone's name, set only on those rows; a phone's token never works as a cookie,
-- nor a cookie as a phone's token. It keeps the passkey or Fleetlayer sign-in of the browser that let it in, so
-- removing that passkey, or a back-channel logout, signs the phone out too.
ALTER TABLE auth_sessions ADD COLUMN phone TEXT;
