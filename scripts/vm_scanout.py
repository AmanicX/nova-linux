"""Read QEMU's EGL-headless scanout through its private VNC socket."""
import socket
import struct


def capture_vnc(path, output):
    with socket.socket(socket.AF_UNIX) as client:
        client.settimeout(5)
        client.connect(str(path))
        with client.makefile("rb") as reply:
            version = b"RFB 003.008\n"
            if reply.read(len(version)) != version:
                raise RuntimeError("Expected RFB 3.8")
            client.sendall(version)
            count = int.from_bytes(reply.read(1), "big")
            if b"\x01" not in reply.read(count):
                raise RuntimeError("Private VNC socket did not offer no-auth security")
            client.sendall(b"\x01")
            if reply.read(4) != b"\0" * 4:
                raise RuntimeError("Private VNC handshake failed")
            client.sendall(b"\x01")
            width, height, name_length = struct.unpack(">HH16xI", reply.read(24))
            reply.read(name_length)
            # Raw rectangles in 32-bit, little-endian BGRX.
            client.sendall(struct.pack(">B3xBBBBHHHBBB3x", 0, 32, 24, 0, 1, 255, 255, 255, 16, 8, 0))
            client.sendall(struct.pack(">BBHHHH", 3, 0, 0, 0, width, height))
            message, count = struct.unpack(">BxH", reply.read(4))
            if message != 0 or count == 0:
                raise RuntimeError("VNC did not return a framebuffer update")
            pixels = bytearray(width * height * 3)
            area = 0
            for _ in range(count):
                x, y, w, h, encoding = struct.unpack(">HHHHi", reply.read(12))
                if encoding != 0 or x + w > width or y + h > height:
                    raise RuntimeError("Unexpected VNC framebuffer rectangle")
                area += w * h
                for row in range(y, y + h):
                    data = reply.read(w * 4)
                    start = (row * width + x) * 3
                    end = start + w * 3
                    pixels[start:end:3] = data[2::4]
                    pixels[start + 1:end:3] = data[1::4]
                    pixels[start + 2:end:3] = data[0::4]
            if area != width * height:
                raise RuntimeError("VNC framebuffer update was incomplete")
            output.write_bytes(f"P6\n{width} {height}\n255\n".encode() + pixels)
