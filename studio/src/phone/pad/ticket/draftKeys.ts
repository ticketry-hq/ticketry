/** What unsent text about a ticket is kept under in this device's storage. */
export const descriptionDraftKey = (ticketId: string) => `description:${ticketId}`;
export const titleDraftKey = (ticketId: string) => `title:${ticketId}`;
export const noteDraftKey = (ticketId: string) => `start:${ticketId}`;
