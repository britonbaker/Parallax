#!/usr/bin/env python3
"""Stand-ins for netns.sh's `tailscale cert` test (ADR 0018), run with -I.

acmedns REGS HTTP DNS
    acme-dns (github.com/joohoi/acme-dns), as far as Headscale's acmedns
    provider and the ACME test CA use it: the /update API, and the TXT
    record each registration serves (the two values written last, as
    acme-dns keeps them), over UDP and TCP. REGS is a JSON file:
    {"<subdomain>": {"username": ..., "password": ..., "name": "<cert name>"}}.
    The record is answered as _acme-challenge.<name> itself, without
    acme-dns's CNAME.

pebble-proxy LISTEN UPSTREAM CERT KEY CA
    In front of Pebble. tailscaled's ACME client polls an order at the
    Location of the finalize reply, which Let's Encrypt sends and Pebble
    doesn't, so this adds it. Everything else passes through as it is, Host
    included, so Pebble's URLs and the requests' signed URLs stay this
    proxy's.
"""
import http.client
import json
import socketserver
import ssl
import struct
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def acmedns(regs_file, http_addr, dns_addr):
    regs = json.load(open(regs_file))
    served = {sub: [] for sub in regs}
    lock = threading.Lock()

    class Update(BaseHTTPRequestHandler):
        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            reg = regs.get(body.get("subdomain"))
            if (self.path != "/update" or reg is None
                    or self.headers["X-Api-User"] != reg["username"]
                    or self.headers["X-Api-Key"] != reg["password"]):
                self.send_response(401)
                self.end_headers()
                return
            with lock:
                served[body["subdomain"]] = (served[body["subdomain"]] + [body["txt"]])[-2:]
            print(f"update {reg['name']}: {body['txt']}", flush=True)
            out = json.dumps({"txt": body["txt"]}).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(out)))
            self.end_headers()
            self.wfile.write(out)

        def log_message(self, *args):
            pass

    def answer(query):
        ident, flags = struct.unpack("!HH", query[:4])
        i, labels = 12, []
        while query[i]:
            labels.append(query[i + 1:i + 1 + query[i]].decode().lower())
            i += 1 + query[i]
        qtype = struct.unpack("!H", query[i + 1:i + 3])[0]
        question = query[12:i + 5]
        name = ".".join(labels)
        mine = [sub for sub, r in regs.items() if name == "_acme-challenge." + r["name"]]
        with lock:
            txts = [t for sub in mine for t in served[sub]] if qtype == 16 else []
        records = b"".join(
            b"\xc0\x0c" + struct.pack("!HHIH", 16, 1, 0, len(t) + 1) + bytes([len(t)]) + t.encode()
            for t in txts)
        # Authoritative; NXDOMAIN for any name it has no registration for.
        rcode = 0 if mine else 3
        head = struct.pack("!HHHHHH", ident, 0x8400 | (flags & 0x0100) | rcode, 1, len(txts), 0, 0)
        return head + question + records

    class Udp(socketserver.BaseRequestHandler):
        def handle(self):
            data, sock = self.request
            sock.sendto(answer(data), self.client_address)

    class Tcp(socketserver.StreamRequestHandler):
        def handle(self):
            while (size := self.rfile.read(2)) and len(size) == 2:
                out = answer(self.rfile.read(struct.unpack("!H", size)[0]))
                self.wfile.write(struct.pack("!H", len(out)) + out)

    host, port = dns_addr.rsplit(":", 1)
    socketserver.ThreadingTCPServer.allow_reuse_address = True
    for server, handler in ((socketserver.ThreadingUDPServer, Udp), (socketserver.ThreadingTCPServer, Tcp)):
        threading.Thread(target=server((host, int(port)), handler).serve_forever, daemon=True).start()
    host, port = http_addr.rsplit(":", 1)
    ThreadingHTTPServer((host, int(port)), Update).serve_forever()


def pebble_proxy(listen, upstream, cert, key, ca):
    up_host, up_port = upstream.rsplit(":", 1)
    to_pebble = ssl.create_default_context(cafile=ca)
    to_pebble.check_hostname = False

    class Proxy(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def relay(self):
            body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
            conn = http.client.HTTPSConnection(up_host, int(up_port), context=to_pebble, timeout=30)
            conn.request(self.command, self.path, body=body or None, headers=dict(self.headers))
            res = conn.getresponse()
            data = res.read()
            self.send_response(res.status)
            for k, v in res.getheaders():
                if k.lower() not in ("content-length", "transfer-encoding", "connection"):
                    self.send_header(k, v)
            if (self.command == "POST" and self.path.startswith("/finalize-order/")
                    and not res.getheader("Location")):
                order = self.path.rsplit("/", 1)[1]
                self.send_header("Location", f"https://{self.headers['Host']}/my-order/{order}")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            if self.command != "HEAD":
                self.wfile.write(data)
            conn.close()

        do_GET = do_POST = do_HEAD = relay

        def log_message(self, *args):
            pass

    host, port = listen.rsplit(":", 1)
    server = ThreadingHTTPServer((host, int(port)), Proxy)
    tls = ssl.create_default_context(ssl.Purpose.CLIENT_AUTH)
    tls.load_cert_chain(cert, key)
    server.socket = tls.wrap_socket(server.socket, server_side=True)
    server.serve_forever()


if __name__ == "__main__":
    {"acmedns": acmedns, "pebble-proxy": pebble_proxy}[sys.argv[1]](*sys.argv[2:])
