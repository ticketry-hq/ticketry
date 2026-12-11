CREATE UNIQUE INDEX worktracker_issue_project_id_sequence_id_55f38730_uniq
               ON worktracker_issue(project_id, sequence_id);
CREATE TABLE board_number_bands(
            owner_mac TEXT PRIMARY KEY, first_number TEXT NOT NULL, step TEXT NOT NULL, high_water TEXT NOT NULL);
CREATE TABLE board_number_grants(
            grant_id TEXT PRIMARY KEY, payload TEXT NOT NULL CHECK(json_valid(payload)),
            join_backup TEXT);
CREATE TABLE board_number_local(
            singleton INTEGER PRIMARY KEY CHECK(singleton=1), mac_id TEXT NOT NULL);
CREATE TABLE board_number_overflow_cursors(
            project_id TEXT PRIMARY KEY, next_number TEXT NOT NULL);
CREATE TABLE board_number_ranges(
            project_id TEXT NOT NULL, first_number INTEGER NOT NULL, last_number INTEGER NOT NULL,
            owner_mac TEXT NOT NULL, next_number INTEGER NOT NULL,
            PRIMARY KEY(project_id, first_number),
            CHECK(first_number BETWEEN 1 AND 99999 AND last_number BETWEEN first_number AND 99999),
            CHECK(next_number BETWEEN first_number AND last_number + 1));
CREATE TABLE board_number_remainders(
            project_id TEXT PRIMARY KEY, owner_mac TEXT NOT NULL, next_number INTEGER NOT NULL
              CHECK(next_number BETWEEN 1 AND 100000));
CREATE TABLE worktracker_issue (
                 id varchar(32) NOT NULL PRIMARY KEY,
                 project_id varchar(32) NOT NULL,
                 sequence_id TEXT NOT NULL DEFAULT '0000000001:0');
CREATE TRIGGER board_ticket_number_immutable
               BEFORE UPDATE OF sequence_id ON worktracker_issue
               WHEN NEW.sequence_id != OLD.sequence_id
               BEGIN SELECT RAISE(ABORT, 'an issued ticket number is immutable'); END;
