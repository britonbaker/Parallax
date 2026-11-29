-- A Tailscale peer is a Headscale user (step 11b, ADR 0016): every node the
-- user logs in is the peer. Node ids and fixed Tailscale addresses are
-- gone. An existing Tailscale peer becomes the user of its own name, but
-- disabled: its name was only a label, and a Headscale user of that name
-- may be someone else. Enabling it (after checking the user) gives that
-- user's devices its grants. The old columns stay, always NULL: dropping
-- them means rebuilding peers under the tables that refer to it, for
-- nothing.

ALTER TABLE peers ADD COLUMN tailscale_user TEXT;
UPDATE peers SET tailscale = 1, tailscale_user = name, enabled = 0,
        tailscale_node_id = NULL, tailscale_address = NULL
    WHERE transport = 'tailscale';
