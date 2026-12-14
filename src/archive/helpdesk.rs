//! Help Desk tickets filed beside the chats they came from.
//!
//! A ticket never changes a message and never reaches WhatsApp: this table is
//! local metadata that ties one API ticket to one archived message.

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::{Archive, Result};

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS helpdesk_tickets (
    ticket_id TEXT PRIMARY KEY,
    chat TEXT NOT NULL,
    message TEXT NOT NULL,
    subject TEXT NOT NULL,
    description TEXT NOT NULL,
    priority TEXT NOT NULL,
    status TEXT NOT NULL,
    customer_id INTEGER,
    created_at TEXT,
    updated_at TEXT,
    history TEXT NOT NULL DEFAULT '[]',
    UNIQUE (chat, message)
);
CREATE INDEX IF NOT EXISTS helpdesk_tickets_chat ON helpdesk_tickets (chat);
";

/// One API ticket and the message it was opened from.
#[derive(Clone, Debug, PartialEq)]
pub struct Ticket {
    pub ticket_id: String,
    pub chat: String,
    pub message: String,
    pub subject: String,
    pub description: String,
    pub priority: String,
    pub status: String,
    pub customer_id: Option<i64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub history: Vec<TicketNote>,
}

/// One status change kept for a ticket's detail view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TicketNote {
    pub status: String,
    pub notes: String,
    pub at: Option<String>,
}

impl Archive {
    /// This chat's tickets, newest first.
    pub fn helpdesk_tickets(&self, chat: &str) -> Result<Vec<Ticket>> {
        let mut statement = self.connection.prepare(
            "SELECT ticket_id, chat, message, subject, description, priority, status,
                    customer_id, created_at, updated_at, history
             FROM helpdesk_tickets WHERE chat = ?1 ORDER BY rowid DESC",
        )?;
        let rows = statement.query_map(params![chat], ticket_row)?;
        rows.collect()
    }

    /// One ticket by its API id.
    pub fn helpdesk_ticket(&self, ticket_id: &str) -> Result<Option<Ticket>> {
        self.connection
            .query_row(
                "SELECT ticket_id, chat, message, subject, description, priority, status,
                        customer_id, created_at, updated_at, history
                 FROM helpdesk_tickets WHERE ticket_id = ?1",
                params![ticket_id],
                ticket_row,
            )
            .optional()
    }

    /// The ticket a message already has, if any.
    pub fn helpdesk_ticket_for_message(&self, chat: &str, message: &str) -> Result<Option<Ticket>> {
        self.connection
            .query_row(
                "SELECT ticket_id, chat, message, subject, description, priority, status,
                        customer_id, created_at, updated_at, history
                 FROM helpdesk_tickets WHERE chat = ?1 AND message = ?2",
                params![chat, message],
                ticket_row,
            )
            .optional()
    }

    /// Files a ticket. One message may have only one ticket.
    pub fn insert_helpdesk_ticket(&self, ticket: &Ticket) -> Result<()> {
        let history = serde_json::to_string(&ticket.history).unwrap_or_else(|_| "[]".to_owned());
        self.connection.execute(
            "INSERT INTO helpdesk_tickets
                (ticket_id, chat, message, subject, description, priority, status,
                 customer_id, created_at, updated_at, history)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                ticket.ticket_id,
                ticket.chat,
                ticket.message,
                ticket.subject,
                ticket.description,
                ticket.priority,
                ticket.status,
                ticket.customer_id,
                ticket.created_at,
                ticket.updated_at,
                history,
            ],
        )?;
        Ok(())
    }

    /// Records a status change and the history that goes with it.
    pub fn set_helpdesk_ticket_status(
        &self,
        ticket_id: &str,
        status: &str,
        updated_at: Option<&str>,
        history: &[TicketNote],
    ) -> Result<()> {
        let history = serde_json::to_string(history).unwrap_or_else(|_| "[]".to_owned());
        self.connection.execute(
            "UPDATE helpdesk_tickets SET status = ?2, updated_at = COALESCE(?3, updated_at),
                    history = ?4
             WHERE ticket_id = ?1",
            params![ticket_id, status, updated_at, history],
        )?;
        Ok(())
    }
}

fn ticket_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Ticket> {
    let history: String = row.get(10)?;
    Ok(Ticket {
        ticket_id: row.get(0)?,
        chat: row.get(1)?,
        message: row.get(2)?,
        subject: row.get(3)?,
        description: row.get(4)?,
        priority: row.get(5)?,
        status: row.get(6)?,
        customer_id: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        history: serde_json::from_str(&history).unwrap_or_default(),
    })
}
