CREATE TABLE "app_budgets" (
	"user_id" text NOT NULL,
	"app" text NOT NULL,
	"daily_limit_micros" bigint,
	"monthly_limit_micros" bigint,
	"low_balance_threshold_micros" bigint,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "app_budgets_user_id_app_pk" PRIMARY KEY("user_id","app")
);
--> statement-breakpoint
ALTER TABLE "app_budgets" ADD CONSTRAINT "app_budgets_user_id_user_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."user"("id") ON DELETE cascade ON UPDATE no action;
