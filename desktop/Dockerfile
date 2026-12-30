# Small Linux desktop that NOCA controls. It is separate from Windows.
FROM debian:13-slim
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      tigervnc-standalone-server tigervnc-tools novnc websockify \
      xfce4-session xfce4-panel xfce4-settings xfwm4 xfdesktop4 xfce4-terminal mousepad thunar \
      adwaita-icon-theme fonts-dejavu-core dbus-x11 at-spi2-core dconf-gsettings-backend \
      gsettings-desktop-schemas libglib2.0-bin procps util-linux scrot ca-certificates openssl tini \
 && useradd -m -s /bin/bash noca
# Official, signed NVIDIA controller archive (checksum checked again here).
COPY downloads/noca-controllers-linux-x86_64-v0.0.2.tar.gz downloads/controller-checksums.txt /tmp/dl/
RUN cd /tmp/dl && grep ' [*]\?noca-controllers-linux-x86_64-v0.0.2.tar.gz$' controller-checksums.txt | sha256sum -c - \
 && mkdir -p /opt/noca && tar -xzf noca-controllers-linux-x86_64-v0.0.2.tar.gz -C /opt/noca && rm -rf /tmp/dl \
 && S=$(find /opt/noca -name noca-host-setup.sh | head -1) && test -n "$S" \
 && ln -s "$(dirname "$S")" /opt/noca-bundle \
 && SUDO_USER=noca bash "$S" \
 && chown -R noca:noca /opt/noca && rm -rf /var/lib/apt/lists/*
COPY desktop/entrypoint.sh desktop/session.sh /usr/local/bin/
RUN sed -i 's/\r$//' /usr/local/bin/entrypoint.sh /usr/local/bin/session.sh && chmod 755 /usr/local/bin/entrypoint.sh /usr/local/bin/session.sh
USER noca
WORKDIR /home/noca
ENTRYPOINT ["tini","-g","--","entrypoint.sh"]
