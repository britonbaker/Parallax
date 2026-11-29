-- Which device of a Tailscale peer a record is from: its Headscale node id,
-- and the name Headscale showed for it then. Empty for WireGuard peers, one
-- device each. The id says which device it was; a new device may pick a
-- familiar name.
ALTER TABLE records ADD COLUMN device_id INTEGER;
ALTER TABLE records ADD COLUMN device TEXT;
