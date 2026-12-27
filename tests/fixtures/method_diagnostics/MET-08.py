from django.contrib import admin


class MyAdmin(admin.ModelAdmin):
    def is_married(self, obj):
        return obj.marital_status == "single"

    is_married.short_description = "Is married"
    is_married.admin_order_field = "marital_status"

    list_display = ("is_married",)
