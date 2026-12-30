package com.qexed.database.api;

import java.sql.Connection;
import java.sql.SQLException;

/** Minimal cross-plugin database service contract (bridge-owned subset). */
public interface DatabaseAPI {
    Connection getConnection() throws SQLException;
    Connection getConnection(SqlType type) throws SQLException;
    <T> T withConnection(SqlWork<T> work) throws SQLException;
    SqlType defaultSqlType();
    boolean mysqlReady();
    boolean sqliteReady();
    RedisClient redis();
    SessionLock sessions();
    boolean redisReady();
    String status();

    @FunctionalInterface
    interface SqlWork<T> {
        T run(Connection connection) throws SQLException;
    }
}
