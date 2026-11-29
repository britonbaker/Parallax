-- A Tailscale peer is a Headscale user (step 11b, ADR 0016): every node the
-- user logs in is the peer. Node ids and fixed Tailscale addresses are
-- gone, and an existing Tailscale peer becomes the user of its own name.
-- The old columns stay, always NULL: dropping them means rebuilding peers
-- under the tables that refer to it, for nothing.

ALTER TABLE peers ADD COLUMN tailscale_user TEXT;
UPDATE peers SET tailscale_user = name, tailscale_node_id = NULL, tailscale_address = NULL
    WHERE tailscale;
