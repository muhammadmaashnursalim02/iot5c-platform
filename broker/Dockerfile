FROM eclipse-mosquitto:2

COPY broker/acl.conf /mosquitto/config/acl.template.conf
COPY broker/entrypoint.sh /entrypoint.sh
RUN sed -i 's/\r$//' /entrypoint.sh && chmod +x /entrypoint.sh

EXPOSE 1884
ENTRYPOINT ["/entrypoint.sh"]
