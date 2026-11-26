ALTER TABLE "usage_events" ADD COLUMN "model" text;
--> statement-breakpoint
ALTER TABLE "usage_events" ADD COLUMN "input_tokens" bigint DEFAULT 0 NOT NULL;
--> statement-breakpoint
ALTER TABLE "usage_events" ADD COLUMN "output_tokens" bigint DEFAULT 0 NOT NULL;
--> statement-breakpoint
ALTER TABLE "usage_events" ADD COLUMN "cache_read_tokens" bigint DEFAULT 0 NOT NULL;
--> statement-breakpoint
ALTER TABLE "usage_events" ADD COLUMN "cache_write_tokens" bigint DEFAULT 0 NOT NULL;
--> statement-breakpoint
ALTER TABLE "usage_events" ADD COLUMN "billable_units" bigint DEFAULT 0 NOT NULL;
--> statement-breakpoint
CREATE INDEX "usage_model_time" ON "usage_events" USING btree ("model","created_at");
